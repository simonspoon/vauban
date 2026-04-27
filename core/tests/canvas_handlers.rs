//! Variant-coverage tests for canvas commands.
//!
//! Every `Command` variant has at least one happy-path test, and every
//! `CanvasError` variant is exercised through at least one path.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use vauban_contract::canvas::{
    CanvasError, CanvasFile, CanvasItem, CanvasSnapshot, ItemId, LayoutSidecar, NodeStyle, Owner,
    OwnerKind, OwnerMap, PatchOp, Touched, UserEdit, View, WatchEvent, CANVAS_SCHEMA_VERSION,
};
use vauban_contract::result::{Principal, PrincipalKind};
use vauban_contract::{Command, Error};

use vauban_core::adapters::memory::{InMemoryCanvasStore, InMemoryEventBus, NoopServer, SeqIdGen};
use vauban_core::ports::{CanvasStore, EventBus};
use vauban_core::{Kernel, Payload};

// ---------- shared helpers ----------

const PATH: &str = "doc.canvas.json";

fn principal() -> Principal {
    Principal {
        id: "test".into(),
        kind: PrincipalKind::System,
    }
}

fn build_kernel() -> (
    Kernel,
    Arc<InMemoryCanvasStore>,
    Arc<InMemoryEventBus>,
    Arc<NoopServer>,
) {
    let store = Arc::new(InMemoryCanvasStore::new());
    let bus = Arc::new(InMemoryEventBus::new());
    let id_gen = Arc::new(SeqIdGen::new());
    let server = Arc::new(NoopServer::new("http://127.0.0.1:9999"));
    let kernel = Kernel::builder()
        .store(store.clone())
        .bus(bus.clone())
        .id_gen(id_gen)
        .server(server.clone())
        .build()
        .expect("all ports wired");
    (kernel, store, bus, server)
}

fn empty_layout() -> LayoutSidecar {
    LayoutSidecar {
        schema_version: CANVAS_SCHEMA_VERSION,
        pins: HashMap::new(),
        view: View::default(),
        touch_flags: Touched::new(),
    }
}

fn node(id: &str, label: &str) -> CanvasItem {
    CanvasItem::Node {
        id: id.into(),
        label: label.into(),
        style: None,
    }
}

fn node_styled(id: &str, label: &str, style: NodeStyle) -> CanvasItem {
    CanvasItem::Node {
        id: id.into(),
        label: label.into(),
        style: Some(style),
    }
}

fn edge(id: &str, from: &str, to: &str) -> CanvasItem {
    CanvasItem::Edge {
        id: id.into(),
        from: from.into(),
        to: to.into(),
        label: None,
        style: None,
        head: None,
    }
}

fn agent_owner() -> Owner {
    Owner {
        owner: OwnerKind::Agent,
        ns: Some("agent".into()),
    }
}

fn user_owner() -> Owner {
    Owner {
        owner: OwnerKind::User,
        ns: None,
    }
}

fn seed_with(
    store: &InMemoryCanvasStore,
    items: Vec<CanvasItem>,
    owners: Vec<(ItemId, Owner)>,
    touched: Touched,
) {
    let mut owner_map = OwnerMap::new();
    for (id, o) in owners {
        owner_map.insert(id, o);
    }
    let file = CanvasFile {
        schema_version: CANVAS_SCHEMA_VERSION,
        owner_map,
        items,
    };
    let mut layout = empty_layout();
    layout.touch_flags = touched;
    store.preload(Some(PATH), file, layout);
}

// ---------- Command::Ping (placeholder kept) ----------

#[test]
fn ping_happy_returns_pong() {
    let (k, _store, _bus, _srv) = build_kernel();
    let res = k.execute(Command::Ping, principal()).unwrap();
    let Payload::Ping(p) = res else {
        panic!("wrong payload");
    };
    assert_eq!(p.pong, "pong");
}

// ---------- Command::GetCanvas ----------

#[test]
fn get_happy_returns_state() {
    let (k, store, _bus, _srv) = build_kernel();
    seed_with(
        &store,
        vec![node("n1", "design")],
        vec![("n1".into(), agent_owner())],
        Touched::new(),
    );
    let res = k
        .execute(
            Command::GetCanvas {
                canvas_path: Some(PATH.into()),
            },
            principal(),
        )
        .unwrap();
    let Payload::CanvasState(state) = res else {
        panic!("wrong payload");
    };
    assert_eq!(state.items.len(), 1);
    assert_eq!(state.owner_map.len(), 1);
}

#[test]
fn get_unknown_path_is_not_found() {
    let (k, _store, _bus, _srv) = build_kernel();
    let err = k
        .execute(
            Command::GetCanvas {
                canvas_path: Some("missing.canvas.json".into()),
            },
            principal(),
        )
        .unwrap_err();
    assert!(matches!(err, Error::Canvas(CanvasError::NotFound(_))));
}

#[test]
fn get_schema_mismatch_returned() {
    let (k, store, _bus, _srv) = build_kernel();
    let bad = CanvasFile {
        schema_version: 99,
        owner_map: OwnerMap::new(),
        items: Vec::new(),
    };
    store.preload(Some(PATH), bad, empty_layout());
    let err = k
        .execute(
            Command::GetCanvas {
                canvas_path: Some(PATH.into()),
            },
            principal(),
        )
        .unwrap_err();
    assert!(matches!(
        err,
        Error::Canvas(CanvasError::SchemaMismatch {
            expected: 1,
            found: 99
        })
    ));
}

#[test]
fn get_io_error_propagates() {
    let (k, store, _bus, _srv) = build_kernel();
    store.inject_error(CanvasError::Io("disk down".into()));
    let err = k
        .execute(
            Command::GetCanvas {
                canvas_path: Some(PATH.into()),
            },
            principal(),
        )
        .unwrap_err();
    assert!(matches!(err, Error::Canvas(CanvasError::Io(_))));
}

// ---------- Command::EmitCanvas ----------

#[test]
fn emit_happy_writes_and_publishes() {
    let (k, store, bus, _srv) = build_kernel();
    let rx = bus.subscribe(PATH.to_string());

    let snapshot = CanvasSnapshot {
        items: vec![node("a", "A"), node("b", "B"), edge("e1", "a", "b")],
    };
    let res = k
        .execute(
            Command::EmitCanvas {
                canvas_path: Some(PATH.into()),
                snapshot,
            },
            principal(),
        )
        .unwrap();
    let Payload::EmitOutcome(out) = res else {
        panic!()
    };
    assert_eq!(out.applied.len(), 3);
    assert!(out.conflicts.is_empty());
    assert!(out.deleted.is_empty());

    let on_disk = store.read(Some(PATH)).unwrap();
    assert_eq!(on_disk.items.len(), 3);
    assert_eq!(on_disk.owner_map.len(), 3);

    let ev = rx.recv_timeout(Duration::from_millis(200)).unwrap();
    match ev {
        WatchEvent::Patch { ops } => {
            assert!(matches!(ops.first(), Some(PatchOp::Upsert { .. })));
        }
        _ => panic!("expected Patch"),
    }
}

#[test]
fn emit_drops_agent_owned_items_absent_from_snapshot() {
    let (k, store, _bus, _srv) = build_kernel();
    seed_with(
        &store,
        vec![node("a", "A"), node("b", "B")],
        vec![("a".into(), agent_owner()), ("b".into(), agent_owner())],
        Touched::new(),
    );
    let snapshot = CanvasSnapshot {
        items: vec![node("a", "A")],
    };
    let res = k
        .execute(
            Command::EmitCanvas {
                canvas_path: Some(PATH.into()),
                snapshot,
            },
            principal(),
        )
        .unwrap();
    let Payload::EmitOutcome(out) = res else {
        panic!()
    };
    assert_eq!(out.deleted, vec!["b".to_string()]);
    let on_disk = store.read(Some(PATH)).unwrap();
    assert_eq!(on_disk.items.len(), 1);
    assert_eq!(on_disk.items[0].id(), "a");
}

#[test]
fn emit_preserves_user_owned_items() {
    let (k, store, _bus, _srv) = build_kernel();
    seed_with(
        &store,
        vec![node("a", "A"), node("u", "user-only")],
        vec![("a".into(), agent_owner()), ("u".into(), user_owner())],
        Touched::new(),
    );
    let snapshot = CanvasSnapshot {
        items: vec![node("a", "A")],
    };
    k.execute(
        Command::EmitCanvas {
            canvas_path: Some(PATH.into()),
            snapshot,
        },
        principal(),
    )
    .unwrap();
    let on_disk = store.read(Some(PATH)).unwrap();
    let ids: Vec<&str> = on_disk.items.iter().map(|i| i.id().as_str()).collect();
    assert!(ids.contains(&"u"));
    assert!(ids.contains(&"a"));
}

#[test]
fn emit_sticky_conflict_keeps_user_value() {
    let (k, store, _bus, _srv) = build_kernel();
    let mut touched = Touched::new();
    touched.insert("a".into(), vec!["label".into()]);
    seed_with(
        &store,
        vec![node("a", "USER VALUE")],
        vec![("a".into(), agent_owner())],
        touched,
    );
    let snapshot = CanvasSnapshot {
        items: vec![node("a", "agent attempt")],
    };
    let res = k
        .execute(
            Command::EmitCanvas {
                canvas_path: Some(PATH.into()),
                snapshot,
            },
            principal(),
        )
        .unwrap();
    let Payload::EmitOutcome(out) = res else {
        panic!()
    };
    assert_eq!(out.conflicts.len(), 1);
    let c = &out.conflicts[0];
    assert_eq!(c.id, "a");
    assert_eq!(c.field, "label");
    assert_eq!(c.user_value, json!("USER VALUE"));
    assert_eq!(c.agent_value, json!("agent attempt"));
    let on_disk = store.read(Some(PATH)).unwrap();
    let CanvasItem::Node { label, .. } = &on_disk.items[0] else {
        panic!()
    };
    assert_eq!(label, "USER VALUE");
}

#[test]
fn emit_validation_fail_on_unknown_edge_endpoint() {
    let (k, _store, _bus, _srv) = build_kernel();
    let snapshot = CanvasSnapshot {
        items: vec![node("a", "A"), edge("e1", "a", "ghost")],
    };
    let err = k
        .execute(
            Command::EmitCanvas {
                canvas_path: Some(PATH.into()),
                snapshot,
            },
            principal(),
        )
        .unwrap_err();
    assert!(matches!(
        err,
        Error::Canvas(CanvasError::ValidationFailed(_))
    ));
}

#[test]
fn emit_user_owned_collision_rejected() {
    let (k, store, _bus, _srv) = build_kernel();
    seed_with(
        &store,
        vec![node("u", "user")],
        vec![("u".into(), user_owner())],
        Touched::new(),
    );
    let snapshot = CanvasSnapshot {
        items: vec![node("u", "agent intrusion")],
    };
    let err = k
        .execute(
            Command::EmitCanvas {
                canvas_path: Some(PATH.into()),
                snapshot,
            },
            principal(),
        )
        .unwrap_err();
    assert!(matches!(
        err,
        Error::Canvas(CanvasError::ValidationFailed(_))
    ));
}

#[test]
fn emit_io_error_propagates() {
    let (k, store, _bus, _srv) = build_kernel();
    store.inject_error(CanvasError::Io("offline".into()));
    let err = k
        .execute(
            Command::EmitCanvas {
                canvas_path: Some(PATH.into()),
                snapshot: CanvasSnapshot {
                    items: vec![node("a", "A")],
                },
            },
            principal(),
        )
        .unwrap_err();
    assert!(matches!(err, Error::Canvas(CanvasError::Io(_))));
}

#[test]
fn emit_schema_mismatch_returned() {
    let (k, store, _bus, _srv) = build_kernel();
    let bad = CanvasFile {
        schema_version: 99,
        owner_map: OwnerMap::new(),
        items: Vec::new(),
    };
    store.preload(Some(PATH), bad, empty_layout());
    let err = k
        .execute(
            Command::EmitCanvas {
                canvas_path: Some(PATH.into()),
                snapshot: CanvasSnapshot { items: vec![] },
            },
            principal(),
        )
        .unwrap_err();
    assert!(matches!(
        err,
        Error::Canvas(CanvasError::SchemaMismatch { .. })
    ));
}

#[test]
fn emit_scratch_mode_works_when_path_none() {
    let (k, store, _bus, _srv) = build_kernel();
    let snapshot = CanvasSnapshot {
        items: vec![node("a", "A")],
    };
    let res = k
        .execute(
            Command::EmitCanvas {
                canvas_path: None,
                snapshot,
            },
            principal(),
        )
        .unwrap();
    let Payload::EmitOutcome(out) = res else {
        panic!()
    };
    assert_eq!(out.applied, vec!["a".to_string()]);
    let on_disk = store.read(None).unwrap();
    assert_eq!(on_disk.items.len(), 1);
}

// ---------- Command::Annotate ----------

#[test]
fn annotate_happy_appends_to_existing_target() {
    let (k, store, bus, _srv) = build_kernel();
    seed_with(
        &store,
        vec![node("a", "A")],
        vec![("a".into(), agent_owner())],
        Touched::new(),
    );
    let rx = bus.subscribe(PATH.to_string());
    let res = k
        .execute(
            Command::Annotate {
                canvas_path: Some(PATH.into()),
                target_id: "a".into(),
                text: "noted".into(),
                anchor: None,
            },
            principal(),
        )
        .unwrap();
    let Payload::AnnotationCreated(c) = res else {
        panic!()
    };
    assert!(!c.id.is_empty());

    let on_disk = store.read(Some(PATH)).unwrap();
    assert_eq!(on_disk.items.len(), 2);
    let ev = rx.recv_timeout(Duration::from_millis(200)).unwrap();
    assert!(matches!(ev, WatchEvent::Patch { .. }));
}

#[test]
fn annotate_target_missing_is_target_not_found() {
    let (k, _store, _bus, _srv) = build_kernel();
    let err = k
        .execute(
            Command::Annotate {
                canvas_path: Some(PATH.into()),
                target_id: "ghost".into(),
                text: "noted".into(),
                anchor: None,
            },
            principal(),
        )
        .unwrap_err();
    assert!(matches!(err, Error::Canvas(CanvasError::TargetNotFound(_))));
}

#[test]
fn annotate_io_error_propagates() {
    let (k, store, _bus, _srv) = build_kernel();
    seed_with(
        &store,
        vec![node("a", "A")],
        vec![("a".into(), agent_owner())],
        Touched::new(),
    );
    store.inject_error(CanvasError::Io("locked".into()));
    let err = k
        .execute(
            Command::Annotate {
                canvas_path: Some(PATH.into()),
                target_id: "a".into(),
                text: "noted".into(),
                anchor: None,
            },
            principal(),
        )
        .unwrap_err();
    assert!(matches!(err, Error::Canvas(CanvasError::Io(_))));
}

// ---------- Command::ServeCanvas ----------

#[test]
fn serve_happy_returns_url() {
    let (k, _store, _bus, srv) = build_kernel();
    let res = k
        .execute(
            Command::ServeCanvas {
                canvas_path: Some(PATH.into()),
                port: Some(8080),
            },
            principal(),
        )
        .unwrap();
    let Payload::ServeStarted(s) = res else {
        panic!()
    };
    assert_eq!(s.url, "http://127.0.0.1:9999");
    assert_eq!(srv.last(), Some((Some(PATH.to_string()), Some(8080))));
}

#[test]
fn serve_io_error_propagates() {
    let (k, _store, _bus, srv) = build_kernel();
    srv.inject_error(CanvasError::Io("port in use".into()));
    let err = k
        .execute(
            Command::ServeCanvas {
                canvas_path: Some(PATH.into()),
                port: Some(8080),
            },
            principal(),
        )
        .unwrap_err();
    assert!(matches!(err, Error::Canvas(CanvasError::Io(_))));
}

// ---------- Command::WatchCanvas ----------

#[test]
fn watch_happy_emits_snapshot_then_patch() {
    let (k, store, bus, _srv) = build_kernel();
    seed_with(
        &store,
        vec![node("a", "A")],
        vec![("a".into(), agent_owner())],
        Touched::new(),
    );
    let rx = k.subscribe(PATH.into(), principal()).unwrap();

    // First event: snapshot.
    let first = rx.recv_timeout(Duration::from_millis(200)).unwrap();
    match first {
        WatchEvent::Snapshot { state } => assert_eq!(state.items.len(), 1),
        _ => panic!("expected Snapshot first"),
    }

    // Publish a patch via the bus and confirm it forwards.
    bus.publish(
        PATH,
        WatchEvent::Patch {
            ops: vec![PatchOp::Delete { id: "a".into() }],
        },
    );
    let next = rx.recv_timeout(Duration::from_millis(200)).unwrap();
    match next {
        WatchEvent::Patch { ops } => match &ops[0] {
            PatchOp::Delete { id } => assert_eq!(id, "a"),
            _ => panic!("expected Delete"),
        },
        _ => panic!("expected Patch"),
    }
}

#[test]
fn watch_unknown_path_is_not_found() {
    let (k, _store, _bus, _srv) = build_kernel();
    let err = k
        .subscribe("missing.canvas.json".into(), principal())
        .unwrap_err();
    assert!(matches!(err, Error::Canvas(CanvasError::NotFound(_))));
}

#[test]
fn watch_schema_mismatch_returned() {
    let (k, store, _bus, _srv) = build_kernel();
    let bad = CanvasFile {
        schema_version: 7,
        owner_map: OwnerMap::new(),
        items: Vec::new(),
    };
    store.preload(Some(PATH), bad, empty_layout());
    let err = k.subscribe(PATH.into(), principal()).unwrap_err();
    assert!(matches!(
        err,
        Error::Canvas(CanvasError::SchemaMismatch { .. })
    ));
}

#[test]
fn watch_via_execute_is_invalid_input() {
    let (k, _store, _bus, _srv) = build_kernel();
    let err = k
        .execute(
            Command::WatchCanvas {
                canvas_path: PATH.into(),
            },
            principal(),
        )
        .unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)));
}

// ---------- Command::ApplyUserEdit ----------

#[test]
fn apply_happy_updates_field_and_flags_touch() {
    let (k, store, bus, _srv) = build_kernel();
    seed_with(
        &store,
        vec![node_styled("a", "old", NodeStyle::Rect)],
        vec![("a".into(), agent_owner())],
        Touched::new(),
    );
    let rx = bus.subscribe(PATH.to_string());
    let res = k
        .execute(
            Command::ApplyUserEdit {
                canvas_path: PATH.into(),
                edit: UserEdit {
                    item_id: "a".into(),
                    field: "label".into(),
                    value: json!("user-edited"),
                    owner: OwnerKind::User,
                },
            },
            principal(),
        )
        .unwrap();
    let Payload::ApplyOk(ok) = res else { panic!() };
    assert!(ok.ok);

    // Touch flag set in layout.
    let layout = store.read_layout(Some(PATH)).unwrap();
    assert_eq!(
        layout.touch_flags.get("a").cloned().unwrap_or_default(),
        vec!["label".to_string()]
    );

    // Item label updated; style untouched.
    let on_disk = store.read(Some(PATH)).unwrap();
    let CanvasItem::Node { label, style, .. } = &on_disk.items[0] else {
        panic!()
    };
    assert_eq!(label, "user-edited");
    assert_eq!(*style, Some(NodeStyle::Rect));

    // Bus saw a Patch with Upsert + Touch.
    let ev = rx.recv_timeout(Duration::from_millis(200)).unwrap();
    match ev {
        WatchEvent::Patch { ops } => {
            assert_eq!(ops.len(), 2);
            assert!(matches!(ops[0], PatchOp::Upsert { .. }));
            assert!(matches!(ops[1], PatchOp::Touch { .. }));
        }
        _ => panic!(),
    }
}

#[test]
fn apply_unknown_path_is_not_found() {
    let (k, _store, _bus, _srv) = build_kernel();
    let err = k
        .execute(
            Command::ApplyUserEdit {
                canvas_path: "missing.canvas.json".into(),
                edit: UserEdit {
                    item_id: "a".into(),
                    field: "label".into(),
                    value: json!("x"),
                    owner: OwnerKind::User,
                },
            },
            principal(),
        )
        .unwrap_err();
    assert!(matches!(err, Error::Canvas(CanvasError::NotFound(_))));
}

#[test]
fn apply_unknown_item_is_not_found() {
    let (k, store, _bus, _srv) = build_kernel();
    seed_with(
        &store,
        vec![node("a", "A")],
        vec![("a".into(), agent_owner())],
        Touched::new(),
    );
    let err = k
        .execute(
            Command::ApplyUserEdit {
                canvas_path: PATH.into(),
                edit: UserEdit {
                    item_id: "ghost".into(),
                    field: "label".into(),
                    value: json!("x"),
                    owner: OwnerKind::User,
                },
            },
            principal(),
        )
        .unwrap_err();
    assert!(matches!(err, Error::Canvas(CanvasError::NotFound(_))));
}

#[test]
fn apply_invalid_field_value_is_validation_failed() {
    let (k, store, _bus, _srv) = build_kernel();
    seed_with(
        &store,
        vec![node_styled("a", "A", NodeStyle::Rect)],
        vec![("a".into(), agent_owner())],
        Touched::new(),
    );
    // Wrong-typed `style` field — a number where an enum string is needed.
    let err = k
        .execute(
            Command::ApplyUserEdit {
                canvas_path: PATH.into(),
                edit: UserEdit {
                    item_id: "a".into(),
                    field: "style".into(),
                    value: json!(42),
                    owner: OwnerKind::User,
                },
            },
            principal(),
        )
        .unwrap_err();
    assert!(matches!(
        err,
        Error::Canvas(CanvasError::ValidationFailed(_))
    ));
}

#[test]
fn apply_io_error_propagates() {
    let (k, store, _bus, _srv) = build_kernel();
    seed_with(
        &store,
        vec![node("a", "A")],
        vec![("a".into(), agent_owner())],
        Touched::new(),
    );
    store.inject_error(CanvasError::Io("disk full".into()));
    let err = k
        .execute(
            Command::ApplyUserEdit {
                canvas_path: PATH.into(),
                edit: UserEdit {
                    item_id: "a".into(),
                    field: "label".into(),
                    value: json!("x"),
                    owner: OwnerKind::User,
                },
            },
            principal(),
        )
        .unwrap_err();
    assert!(matches!(err, Error::Canvas(CanvasError::Io(_))));
}

// ---------- end-to-end SPEC acceptance: re-emit after touch ----------

#[test]
fn user_rename_makes_subsequent_emit_conflict_until_release() {
    let (k, _store, _bus, _srv) = build_kernel();
    // 1. Agent emits node A with label "agent".
    k.execute(
        Command::EmitCanvas {
            canvas_path: Some(PATH.into()),
            snapshot: CanvasSnapshot {
                items: vec![node("a", "agent")],
            },
        },
        principal(),
    )
    .unwrap();
    // 2. User edits A.label.
    k.execute(
        Command::ApplyUserEdit {
            canvas_path: PATH.into(),
            edit: UserEdit {
                item_id: "a".into(),
                field: "label".into(),
                value: json!("user"),
                owner: OwnerKind::User,
            },
        },
        principal(),
    )
    .unwrap();
    // 3. Agent re-emits with original label.
    let res = k
        .execute(
            Command::EmitCanvas {
                canvas_path: Some(PATH.into()),
                snapshot: CanvasSnapshot {
                    items: vec![node("a", "agent")],
                },
            },
            principal(),
        )
        .unwrap();
    let Payload::EmitOutcome(out) = res else {
        panic!()
    };
    assert_eq!(out.conflicts.len(), 1);
    assert_eq!(out.conflicts[0].user_value, json!("user"));
    assert_eq!(out.conflicts[0].agent_value, json!("agent"));
}
