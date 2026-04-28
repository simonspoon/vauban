//! Canvas command handlers. One function per Command variant.
//!
//! All side effects flow through ports held by [`Kernel`]. Handlers
//! validate inputs, orchestrate store + bus + id-gen + server, and
//! return contract types. No fs, no net, no logging here.
//!
//! Reconciliation rules for [`Command::EmitCanvas`]:
//!   * agent-owned items absent from the snapshot → deleted
//!   * user-owned items → never touched by an agent emit
//!   * fields the user has touched on agent-owned items → sticky
//!     (current value preserved; agent's intended value reported as a
//!     [`Conflict`])
//!   * id collision between snapshot item and a user-owned item →
//!     [`CanvasError::ValidationFailed`]
//!
//! Validation rules (snapshot or post-edit):
//!   * every `Edge.from` / `Edge.to` resolves to a node or group id
//!   * every `Label.target` / `Annotation.target` resolves
//!   * groups do not contain themselves (no immediate self-cycle)
//!   * ids unique within a single canvas
//!
//! Schema rules:
//!   * read with `schema_version != CANVAS_SCHEMA_VERSION` → mismatch
//!   * write always uses [`CANVAS_SCHEMA_VERSION`]

use std::collections::{HashMap, HashSet};
use std::sync::mpsc;
use std::thread;

use serde_json::Value;
use vauban_contract::canvas::{
    AnnotationAnchor, AnnotationCreated, ApplyOk, CanvasError, CanvasFile, CanvasItem,
    CanvasSnapshot, CanvasState, Conflict, EmitOutcome, ItemId, LayoutSidecar, Owner, OwnerKind,
    OwnerMap, PatchOp, Pin, ServeStarted, Touched, UserEdit, WatchEvent, CANVAS_SCHEMA_VERSION,
};
use vauban_contract::{Error, Principal};

use crate::kernel::Kernel;

// ---------- GetCanvas ----------

/// Handle `Command::GetCanvas`.
///
/// `canvas_path = None` selects the scratch slot. If the slot was
/// never written (no agent emit, no user edit), returns
/// [`CanvasError::NotFound`].
pub fn get(k: &Kernel, _principal: Principal, path: Option<String>) -> Result<CanvasState, Error> {
    let p = path.as_deref();
    let file = read_versioned(k, p)?;
    let layout = read_layout_versioned(k, p)?;
    Ok(CanvasState {
        items: file.items,
        owner_map: file.owner_map,
        touched: layout.touch_flags,
    })
}

// ---------- EmitCanvas ----------

/// Handle `Command::EmitCanvas`.
pub fn emit(
    k: &Kernel,
    _principal: Principal,
    path: Option<String>,
    snapshot: CanvasSnapshot,
) -> Result<EmitOutcome, Error> {
    let p = path.as_deref();
    let mut file = read_or_init(k, p)?;
    let mut layout = read_or_init_layout(k, p)?;

    // Snapshot internal validation: ids unique, refs resolve.
    validate_snapshot(&snapshot.items)?;

    let snapshot_ids: HashSet<ItemId> = snapshot.items.iter().map(|i| i.id().clone()).collect();

    // Reject collisions against user-owned items first — fail before
    // any side effect lands.
    for item in &snapshot.items {
        let id = item.id();
        if let Some(o) = file.owner_map.get(id) {
            if matches!(o.owner, OwnerKind::User) {
                return Err(Error::from(CanvasError::ValidationFailed(format!(
                    "id collision with user-owned item: {id}"
                ))));
            }
        }
    }

    // Plan deletions: agent-owned items absent from snapshot.
    let mut deleted: Vec<ItemId> = file
        .owner_map
        .iter()
        .filter(|(id, o)| matches!(o.owner, OwnerKind::Agent) && !snapshot_ids.contains(*id))
        .map(|(id, _)| id.clone())
        .collect();
    deleted.sort();

    // Index existing items by id for quick lookup. Drain user-owned
    // out so we re-append them at the end of the merged list.
    let mut existing: HashMap<ItemId, CanvasItem> = file
        .items
        .into_iter()
        .map(|i| (i.id().clone(), i))
        .collect();

    let mut applied: Vec<ItemId> = Vec::new();
    let mut conflicts: Vec<Conflict> = Vec::new();
    let mut merged_agent: Vec<CanvasItem> = Vec::with_capacity(snapshot.items.len());

    for incoming in snapshot.items {
        let id = incoming.id().clone();
        let touched_fields = layout.touch_flags.get(&id).cloned().unwrap_or_default();

        match existing.remove(&id) {
            // New agent-owned item.
            None => {
                file.owner_map.insert(
                    id.clone(),
                    Owner {
                        owner: OwnerKind::Agent,
                        ns: Some("agent".into()),
                    },
                );
                merged_agent.push(incoming);
                applied.push(id);
            }
            // Item already present. Merge per-field, honour touch flags.
            Some(prior) => {
                if std::mem::discriminant(&prior) != std::mem::discriminant(&incoming) {
                    return Err(Error::from(CanvasError::ValidationFailed(format!(
                        "kind change forbidden for id: {id}"
                    ))));
                }
                let (merged, item_conflicts) = merge_item(&prior, &incoming, &touched_fields)?;
                if !item_conflicts.is_empty() {
                    conflicts.extend(item_conflicts);
                }
                if merged != prior {
                    applied.push(id.clone());
                }
                merged_agent.push(merged);
            }
        }
    }

    // Apply deletions to owner_map + layout sidecar.
    for id in &deleted {
        existing.remove(id);
        file.owner_map.remove(id);
        layout.touch_flags.remove(id);
        layout.pins.remove(id);
    }

    // Compose final item list: agent-side merge order first, then
    // user-owned leftovers in id order for determinism.
    let mut new_items: Vec<CanvasItem> = merged_agent;
    let mut leftover: Vec<(ItemId, CanvasItem)> = existing.into_iter().collect();
    leftover.sort_by(|a, b| a.0.cmp(&b.0));
    for (_, item) in leftover {
        new_items.push(item);
    }
    file.items = new_items;
    file.schema_version = CANVAS_SCHEMA_VERSION;

    // Final validation on the merged state.
    validate_canvas(&file)?;

    k.store.write(p, &file, &layout).map_err(Error::from)?;

    // Deduplicate `applied` while preserving first-seen order.
    let mut dedup_applied: Vec<ItemId> = Vec::with_capacity(applied.len());
    let mut applied_seen: HashSet<ItemId> = HashSet::new();
    for id in applied {
        if applied_seen.insert(id.clone()) {
            dedup_applied.push(id);
        }
    }

    if let Some(path_str) = p {
        publish_emit_patch(k, path_str, &dedup_applied, &deleted, &file);
    }

    Ok(EmitOutcome {
        applied: dedup_applied,
        conflicts,
        deleted,
    })
}

// ---------- Annotate ----------

/// Handle `Command::Annotate`. Sugar over `EmitCanvas` for one shape.
pub fn annotate(
    k: &Kernel,
    _principal: Principal,
    path: Option<String>,
    target_id: ItemId,
    text: String,
    anchor: Option<AnnotationAnchor>,
) -> Result<AnnotationCreated, Error> {
    let p = path.as_deref();
    let mut file = read_or_init(k, p)?;
    let layout = read_or_init_layout(k, p)?;

    // Target must already exist (otherwise the annotation has nothing
    // to attach to).
    if !file.items.iter().any(|i| i.id() == &target_id) {
        return Err(Error::from(CanvasError::TargetNotFound(target_id)));
    }

    let id = k.id_gen.next_id();
    if file.items.iter().any(|i| i.id() == &id) {
        return Err(Error::from(CanvasError::ValidationFailed(format!(
            "id_gen produced duplicate id: {id}"
        ))));
    }

    let item = CanvasItem::Annotation {
        id: id.clone(),
        target: target_id,
        text,
        anchor,
    };
    file.items.push(item.clone());
    file.owner_map.insert(
        id.clone(),
        Owner {
            owner: OwnerKind::Agent,
            ns: Some("agent".into()),
        },
    );
    file.schema_version = CANVAS_SCHEMA_VERSION;

    validate_canvas(&file)?;
    k.store.write(p, &file, &layout).map_err(Error::from)?;

    if let Some(path_str) = p {
        let owner = file.owner_map.get(&id).cloned().expect("just inserted");
        let ops = vec![PatchOp::Upsert { item, owner }];
        k.bus.publish(path_str, WatchEvent::Patch { ops });
    }

    Ok(AnnotationCreated { id })
}

// ---------- ServeCanvas ----------

/// Handle `Command::ServeCanvas`.
pub fn serve(
    k: &Kernel,
    _principal: Principal,
    path: Option<String>,
    port: Option<u16>,
) -> Result<ServeStarted, Error> {
    let url = k.server.bind(path.as_deref(), port).map_err(Error::from)?;
    Ok(ServeStarted { url })
}

// ---------- ApplyUserEdit ----------

/// Handle `Command::ApplyUserEdit`.
pub fn apply(
    k: &Kernel,
    _principal: Principal,
    path: String,
    edit: UserEdit,
) -> Result<ApplyOk, Error> {
    let p = Some(path.as_str());

    if !k.store.exists(p) {
        return Err(Error::from(CanvasError::NotFound(path)));
    }

    let mut file = read_versioned(k, p)?;
    let mut layout = read_or_init_layout(k, p)?;

    let pos = file
        .items
        .iter()
        .position(|i| i.id() == &edit.item_id)
        .ok_or_else(|| Error::from(CanvasError::NotFound(edit.item_id.clone())))?;

    let updated = apply_field(&file.items[pos], &edit.field, edit.value.clone())?;
    file.items[pos] = updated;

    // If the item was agent-owned, record the field as user-touched so
    // subsequent agent emits surface a Conflict instead of overwriting.
    let prior_owner = file.owner_map.get(&edit.item_id).cloned().unwrap_or(Owner {
        owner: OwnerKind::Agent,
        ns: Some("agent".into()),
    });

    let mut touched_now = false;
    if matches!(prior_owner.owner, OwnerKind::Agent) {
        let entry = layout.touch_flags.entry(edit.item_id.clone()).or_default();
        if !entry.contains(&edit.field) {
            entry.push(edit.field.clone());
            touched_now = true;
        }
    }

    if !file.owner_map.contains_key(&edit.item_id) {
        // Item with no owner record — pin to user since this command
        // owns the item per SPEC.
        file.owner_map.insert(
            edit.item_id.clone(),
            Owner {
                owner: edit.owner,
                ns: None,
            },
        );
    }

    file.schema_version = CANVAS_SCHEMA_VERSION;
    validate_canvas(&file)?;
    k.store.write(p, &file, &layout).map_err(Error::from)?;

    let owner_for_event = file
        .owner_map
        .get(&edit.item_id)
        .cloned()
        .unwrap_or(prior_owner);
    let mut ops: Vec<PatchOp> = Vec::with_capacity(2);
    ops.push(PatchOp::Upsert {
        item: file.items[pos].clone(),
        owner: owner_for_event,
    });
    if touched_now {
        ops.push(PatchOp::Touch {
            id: edit.item_id.clone(),
            field: edit.field.clone(),
        });
    }
    k.bus.publish(&path, WatchEvent::Patch { ops });

    Ok(ApplyOk { ok: true })
}

// ---------- PinItem ----------

/// Handle `Command::PinItem`. Persist a user-pinned coordinate to the
/// layout sidecar and broadcast a `PatchOp::Pin` so other watchers see
/// the move. Item must exist in the canvas; otherwise `NotFound`.
///
/// Layout-only mutation — `CanvasFile.items` and `OwnerMap` are unchanged.
pub fn pin(
    k: &Kernel,
    _principal: Principal,
    path: String,
    item_id: ItemId,
    x: f64,
    y: f64,
) -> Result<ApplyOk, Error> {
    let p = Some(path.as_str());

    if !k.store.exists(p) {
        return Err(Error::from(CanvasError::NotFound(path)));
    }

    let file = read_versioned(k, p)?;
    let mut layout = read_or_init_layout(k, p)?;

    if !file.items.iter().any(|i| i.id() == &item_id) {
        return Err(Error::from(CanvasError::NotFound(item_id)));
    }

    let prior = layout.pins.get(&item_id).cloned();
    let next = Pin {
        x,
        y,
        edge_anchors: prior.as_ref().and_then(|p| p.edge_anchors.clone()),
    };
    let unchanged = matches!(&prior, Some(p) if p.x == x && p.y == y);
    layout.pins.insert(item_id.clone(), next);
    layout.schema_version = CANVAS_SCHEMA_VERSION;
    k.store.write(p, &file, &layout).map_err(Error::from)?;

    if !unchanged {
        k.bus.publish(
            &path,
            WatchEvent::Patch {
                ops: vec![PatchOp::Pin {
                    id: item_id,
                    x,
                    y,
                }],
            },
        );
    }

    Ok(ApplyOk { ok: true })
}

// ---------- WatchCanvas ----------

/// Handle `Command::WatchCanvas`. Subscribe shape — returns a receiver.
///
/// First event is always `WatchEvent::Snapshot` derived from the
/// current on-disk state; subsequent events are forwarded from the bus.
/// If the layout sidecar has persisted pins, a `WatchEvent::Patch`
/// carrying one `PatchOp::Pin` per pinned item is emitted right after
/// the snapshot so reconnecting watchers see prior positions.
pub fn watch(
    k: &Kernel,
    principal: Principal,
    path: String,
) -> Result<mpsc::Receiver<WatchEvent>, Error> {
    if !k.store.exists(Some(&path)) {
        return Err(Error::from(CanvasError::NotFound(path)));
    }
    // Snapshot first — surfaces SchemaMismatch + Io before subscribe.
    let initial = get(k, principal, Some(path.clone()))?;
    let layout = read_layout_versioned(k, Some(&path))?;

    // Bridge bus → caller channel. Snapshot lands first.
    let (tx, rx) = mpsc::channel::<WatchEvent>();
    tx.send(WatchEvent::Snapshot { state: initial })
        .map_err(|e| Error::Internal(e.to_string()))?;

    if !layout.pins.is_empty() {
        let pin_ops: Vec<PatchOp> = layout
            .pins
            .iter()
            .map(|(id, p)| PatchOp::Pin {
                id: id.clone(),
                x: p.x,
                y: p.y,
            })
            .collect();
        tx.send(WatchEvent::Patch { ops: pin_ops })
            .map_err(|e| Error::Internal(e.to_string()))?;
    }

    let bus_rx = k.bus.subscribe(path);
    thread::spawn(move || {
        while let Ok(ev) = bus_rx.recv() {
            if tx.send(ev).is_err() {
                break;
            }
        }
    });

    Ok(rx)
}

// ---------- helpers ----------

fn read_versioned(k: &Kernel, path: Option<&str>) -> Result<CanvasFile, Error> {
    let file = k.store.read(path).map_err(Error::from)?;
    if file.schema_version != CANVAS_SCHEMA_VERSION {
        return Err(Error::from(CanvasError::SchemaMismatch {
            expected: CANVAS_SCHEMA_VERSION,
            found: file.schema_version,
        }));
    }
    Ok(file)
}

fn read_layout_versioned(k: &Kernel, path: Option<&str>) -> Result<LayoutSidecar, Error> {
    match k.store.read_layout(path) {
        Ok(l) => {
            if l.schema_version != CANVAS_SCHEMA_VERSION {
                return Err(Error::from(CanvasError::SchemaMismatch {
                    expected: CANVAS_SCHEMA_VERSION,
                    found: l.schema_version,
                }));
            }
            Ok(l)
        }
        Err(CanvasError::NotFound(_)) => Ok(default_layout()),
        Err(other) => Err(Error::from(other)),
    }
}

fn read_or_init(k: &Kernel, path: Option<&str>) -> Result<CanvasFile, Error> {
    match k.store.read(path) {
        Ok(file) => {
            if file.schema_version != CANVAS_SCHEMA_VERSION {
                return Err(Error::from(CanvasError::SchemaMismatch {
                    expected: CANVAS_SCHEMA_VERSION,
                    found: file.schema_version,
                }));
            }
            Ok(file)
        }
        Err(CanvasError::NotFound(_)) => Ok(CanvasFile {
            schema_version: CANVAS_SCHEMA_VERSION,
            owner_map: OwnerMap::new(),
            items: Vec::new(),
        }),
        Err(other) => Err(Error::from(other)),
    }
}

fn read_or_init_layout(k: &Kernel, path: Option<&str>) -> Result<LayoutSidecar, Error> {
    read_layout_versioned(k, path)
}

fn default_layout() -> LayoutSidecar {
    LayoutSidecar {
        schema_version: CANVAS_SCHEMA_VERSION,
        pins: HashMap::new(),
        view: Default::default(),
        touch_flags: Touched::new(),
    }
}

/// Diff prior vs incoming for one item, honouring touched fields. The
/// returned item carries user-sticky values; the conflict list reports
/// every field the agent tried to overwrite that the user had touched
/// to a different value.
fn merge_item(
    prior: &CanvasItem,
    incoming: &CanvasItem,
    touched: &[String],
) -> Result<(CanvasItem, Vec<Conflict>), Error> {
    let prior_json = item_to_json(prior)?;
    let incoming_json = item_to_json(incoming)?;
    let id = incoming.id().clone();

    let prior_obj = prior_json.as_object().expect("item serialises as object");
    let incoming_obj = incoming_json
        .as_object()
        .expect("item serialises as object");

    let mut merged = prior_obj.clone();
    let mut conflicts: Vec<Conflict> = Vec::new();

    let touched_set: HashSet<&str> = touched.iter().map(String::as_str).collect();

    for (key, v_in) in incoming_obj {
        if key == "kind" || key == "id" {
            continue;
        }
        let v_prior = prior_obj.get(key).cloned().unwrap_or(Value::Null);
        if touched_set.contains(key.as_str()) {
            if v_in != &v_prior {
                conflicts.push(Conflict {
                    id: id.clone(),
                    field: key.clone(),
                    agent_value: v_in.clone(),
                    user_value: v_prior,
                });
            }
            // Sticky: do not overwrite.
        } else {
            merged.insert(key.clone(), v_in.clone());
        }
    }

    // Drop fields the agent omitted, unless sticky — except structural.
    let in_keys: HashSet<&str> = incoming_obj.keys().map(|s| s.as_str()).collect();
    let to_clear: Vec<String> = prior_obj
        .keys()
        .filter(|k| {
            *k != "kind"
                && *k != "id"
                && !in_keys.contains(k.as_str())
                && !touched_set.contains(k.as_str())
        })
        .cloned()
        .collect();
    for key in to_clear {
        merged.remove(&key);
    }

    let merged_value = Value::Object(merged);
    let merged_item: CanvasItem = serde_json::from_value(merged_value)
        .map_err(|e| Error::from(CanvasError::ValidationFailed(e.to_string())))?;
    Ok((merged_item, conflicts))
}

fn item_to_json(item: &CanvasItem) -> Result<Value, Error> {
    serde_json::to_value(item)
        .map_err(|e| Error::from(CanvasError::ValidationFailed(e.to_string())))
}

/// Apply a single user field edit to one item. Reserialises through
/// JSON so per-variant types are honoured by serde.
fn apply_field(item: &CanvasItem, field: &str, value: Value) -> Result<CanvasItem, Error> {
    if field == "kind" || field == "id" {
        return Err(Error::from(CanvasError::ValidationFailed(format!(
            "field {field} is structural and not editable"
        ))));
    }
    let mut json = item_to_json(item)?;
    let obj = json
        .as_object_mut()
        .ok_or_else(|| Error::from(CanvasError::ValidationFailed("item not object".into())))?;
    if value == Value::Null {
        obj.remove(field);
    } else {
        obj.insert(field.to_string(), value);
    }
    serde_json::from_value(json)
        .map_err(|e| Error::from(CanvasError::ValidationFailed(e.to_string())))
}

fn validate_snapshot(items: &[CanvasItem]) -> Result<(), Error> {
    let mut seen: HashSet<&ItemId> = HashSet::new();
    for item in items {
        if !seen.insert(item.id()) {
            return Err(Error::from(CanvasError::ValidationFailed(format!(
                "duplicate id in snapshot: {}",
                item.id()
            ))));
        }
    }
    let known: HashSet<&ItemId> = items.iter().map(CanvasItem::id).collect();
    for item in items {
        match item {
            CanvasItem::Edge { from, to, id, .. } => {
                if !known.contains(from) {
                    return Err(Error::from(CanvasError::ValidationFailed(format!(
                        "edge {id}: unknown endpoint {from}"
                    ))));
                }
                if !known.contains(to) {
                    return Err(Error::from(CanvasError::ValidationFailed(format!(
                        "edge {id}: unknown endpoint {to}"
                    ))));
                }
            }
            CanvasItem::Group { id, children, .. } => {
                if children.iter().any(|c| c == id) {
                    return Err(Error::from(CanvasError::ValidationFailed(format!(
                        "group {id} contains itself"
                    ))));
                }
                for c in children {
                    if !known.contains(c) {
                        return Err(Error::from(CanvasError::ValidationFailed(format!(
                            "group {id}: unknown child {c}"
                        ))));
                    }
                }
            }
            CanvasItem::Label { id, target, .. } | CanvasItem::Annotation { id, target, .. } => {
                if !known.contains(target) {
                    return Err(Error::from(CanvasError::ValidationFailed(format!(
                        "{id}: target {target} not in snapshot"
                    ))));
                }
            }
            CanvasItem::Node { .. } => {}
        }
    }
    Ok(())
}

/// Validate the merged on-disk state. Same predicates as
/// `validate_snapshot`, but over the full canvas (snapshot + retained
/// user-owned items).
fn validate_canvas(file: &CanvasFile) -> Result<(), Error> {
    validate_snapshot(&file.items)
}

fn publish_emit_patch(
    k: &Kernel,
    path: &str,
    applied: &[ItemId],
    deleted: &[ItemId],
    file: &CanvasFile,
) {
    if applied.is_empty() && deleted.is_empty() {
        return;
    }
    let mut ops: Vec<PatchOp> = Vec::with_capacity(applied.len() + deleted.len());
    let by_id: HashMap<&ItemId, &CanvasItem> = file.items.iter().map(|i| (i.id(), i)).collect();
    for id in applied {
        if let Some(item) = by_id.get(id) {
            let owner = file.owner_map.get(id).cloned().unwrap_or(Owner {
                owner: OwnerKind::Agent,
                ns: Some("agent".into()),
            });
            ops.push(PatchOp::Upsert {
                item: (*item).clone(),
                owner,
            });
        }
    }
    for id in deleted {
        ops.push(PatchOp::Delete { id: id.clone() });
    }
    if !ops.is_empty() {
        k.bus.publish(path, WatchEvent::Patch { ops });
    }
}
