//! Hand-rolled openapi-equivalent schema doc, derived from contract
//! types via serde. The doc is constructed at runtime — not hand-typed
//! field names — so contract drift changes the output automatically.
//!
//! The committed `server/api-schema.json` must equal the output of
//! `build_schema()`. The `schema_matches_contract` test enforces this.

use serde_json::{json, Value};

use vauban_contract::canvas::{
    AnnotationCreated, ApplyOk, CanvasItem, CanvasSnapshot, CanvasState, Conflict, EmitOutcome,
    NodeStyle, OwnerKind, OwnerMap, PatchOp, ServeStarted, Touched, UserEdit, WatchEvent,
};

/// Build the full schema JSON value.
pub fn build_schema() -> Value {
    json!({
        "openapi_equivalent": "0.1",
        "title": "vauban-server",
        "contract_ref": {
            "sha": "6c069cad4c75882ee75d2cfa4c64edfedfff89e8",
            "version": "0.1.0"
        },
        "routes": [
            {
                "method": "GET",
                "path": "/",
                "response_content_type": "text/html",
                "description": "Viewer shell (dark mode)."
            },
            {
                "method": "GET",
                "path": "/api/canvas",
                "command": "GetCanvas",
                "query_params": [
                    { "name": "path", "required": false,
                      "description": "Canvas file path. Omit for scratch slot." }
                ],
                "response_content_type": "application/json",
                "response_shape_sample": sample_canvas_state(),
                "description": "Maps to Command::GetCanvas. Returns CanvasState."
            },
            {
                "method": "POST",
                "path": "/api/canvas/emit",
                "command": "EmitCanvas",
                "request_shape_sample": sample_emit_request(),
                "response_content_type": "application/json",
                "response_shape_sample": sample_emit_outcome(),
                "description": "Maps to Command::EmitCanvas. Returns EmitOutcome."
            },
            {
                "method": "POST",
                "path": "/api/canvas/annotate",
                "command": "Annotate",
                "request_shape_sample": sample_annotate_request(),
                "response_content_type": "application/json",
                "response_shape_sample": sample_annotation_created(),
                "description": "Maps to Command::Annotate. Returns AnnotationCreated."
            },
            {
                "method": "POST",
                "path": "/api/canvas/serve",
                "command": "ServeCanvas",
                "request_shape_sample": sample_serve_request(),
                "response_content_type": "application/json",
                "response_shape_sample": sample_serve_started(),
                "description": "Maps to Command::ServeCanvas. Returns ServeStarted (URL of the running viewer)."
            },
            {
                "method": "GET",
                "path": "/api/canvas/watch",
                "command": "WatchCanvas",
                "query_params": [
                    { "name": "path", "required": true,
                      "description": "Canvas file path to watch." }
                ],
                "response_content_type": "text/event-stream",
                "event_shape_sample_snapshot": sample_watch_snapshot(),
                "event_shape_sample_patch": sample_watch_patch(),
                "description": "Maps to Command::WatchCanvas (subscribe shape). SSE stream of WatchEvent. First event is Snapshot; subsequent events are Patch."
            },
            {
                "method": "POST",
                "path": "/api/canvas/apply_user_edit",
                "command": "ApplyUserEdit",
                "request_shape_sample": sample_apply_edit_request(),
                "response_content_type": "application/json",
                "response_shape_sample": sample_apply_ok(),
                "description": "Maps to Command::ApplyUserEdit. Returns ApplyOk."
            },
            {
                "method": "POST",
                "path": "/api/canvas/pin",
                "command": "PinItem",
                "request_shape_sample": sample_pin_request(),
                "response_content_type": "application/json",
                "response_shape_sample": sample_apply_ok(),
                "description": "Maps to Command::PinItem. Persists a user-pinned coordinate to the layout sidecar and broadcasts PatchOp::Pin via the bus."
            }
        ],
        "error_status_map": {
            "NotFound": 404,
            "InvalidInput": 400,
            "Storage": 500,
            "Internal": 500,
            "Canvas.NotFound": 404,
            "Canvas.TargetNotFound": 404,
            "Canvas.SchemaMismatch": 409,
            "Canvas.ValidationFailed": 400,
            "Canvas.Io": 500
        }
    })
}

fn sample_canvas_state() -> Value {
    let s = CanvasState {
        items: vec![CanvasItem::Node {
            id: "n1".into(),
            label: "design".into(),
            style: Some(NodeStyle::Rect),
        }],
        owner_map: OwnerMap::new(),
        touched: Touched::new(),
    };
    serde_json::to_value(s).expect("CanvasState serializes")
}

fn sample_emit_request() -> Value {
    json!({
        "canvas_path": "doc.canvas.json",
        "snapshot": serde_json::to_value(CanvasSnapshot {
            items: vec![CanvasItem::Node {
                id: "n1".into(),
                label: "design".into(),
                style: None,
            }],
        }).expect("CanvasSnapshot serializes")
    })
}

fn sample_emit_outcome() -> Value {
    let o = EmitOutcome {
        applied: vec!["n1".into()],
        conflicts: vec![Conflict {
            id: "n1".into(),
            field: "label".into(),
            agent_value: json!("from agent"),
            user_value: json!("from user"),
        }],
        deleted: vec![],
    };
    serde_json::to_value(o).expect("EmitOutcome serializes")
}

fn sample_annotate_request() -> Value {
    json!({
        "canvas_path": "doc.canvas.json",
        "target_id": "n1",
        "text": "TODO: confirm",
        "anchor": null
    })
}

fn sample_annotation_created() -> Value {
    let a = AnnotationCreated {
        id: "ann-00000001".into(),
    };
    serde_json::to_value(a).expect("AnnotationCreated serializes")
}

fn sample_serve_request() -> Value {
    json!({
        "canvas_path": "doc.canvas.json",
        "port": null
    })
}

fn sample_serve_started() -> Value {
    let s = ServeStarted {
        url: "http://127.0.0.1:8080".into(),
    };
    serde_json::to_value(s).expect("ServeStarted serializes")
}

fn sample_watch_snapshot() -> Value {
    let e = WatchEvent::Snapshot {
        state: CanvasState {
            items: vec![],
            owner_map: OwnerMap::new(),
            touched: Touched::new(),
        },
    };
    serde_json::to_value(e).expect("WatchEvent::Snapshot serializes")
}

fn sample_watch_patch() -> Value {
    let e = WatchEvent::Patch {
        ops: vec![PatchOp::Delete { id: "n1".into() }],
    };
    serde_json::to_value(e).expect("WatchEvent::Patch serializes")
}

fn sample_apply_edit_request() -> Value {
    json!({
        "canvas_path": "doc.canvas.json",
        "edit": serde_json::to_value(UserEdit {
            item_id: "n1".into(),
            field: "label".into(),
            value: json!("design v2"),
            owner: OwnerKind::User,
        }).expect("UserEdit serializes")
    })
}

fn sample_apply_ok() -> Value {
    let a = ApplyOk { ok: true };
    serde_json::to_value(a).expect("ApplyOk serializes")
}

fn sample_pin_request() -> Value {
    json!({
        "canvas_path": "doc.canvas.json",
        "item_id": "n1",
        "x": 240.0,
        "y": 120.0
    })
}
