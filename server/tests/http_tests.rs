//! HTTP integration tests for the server skin.
//!
//! Strategy:
//!   - Build a Kernel with in-memory adapters per test (hermetic).
//!   - Serve `build_router` on a fresh OS-assigned port.
//!   - Exercise the routes via reqwest, plus SSE via byte stream.
//!
//! Covers:
//!   - happy path per Command (GetCanvas, EmitCanvas, Annotate,
//!     ServeCanvas, WatchCanvas SSE, ApplyUserEdit, plus the static
//!     viewer html)
//!   - port-conflict exit path (spawns the real binary)
//!   - schema drift (committed api-schema.json matches lib output)
//!   - Error variant → HTTP status mapping (every contract Error
//!     variant including each CanvasError variant)

use std::net::SocketAddr;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;
use futures::StreamExt;
use serde_json::json;

use vauban_contract::canvas::{
    CanvasError, CanvasItem, CanvasSnapshot, CanvasState, OwnerKind, UserEdit, WatchEvent,
};
use vauban_contract::result::PrincipalKind;
use vauban_contract::{Command, Error, Principal};
use vauban_core::adapters::memory::{InMemoryCanvasStore, InMemoryEventBus, NoopServer, SeqIdGen};
use vauban_core::Kernel;

use vauban_server::{build_router, error::status_for, AppState};

fn anon() -> Principal {
    Principal {
        id: "test".into(),
        kind: PrincipalKind::Human,
    }
}

fn test_kernel() -> Kernel {
    Kernel::builder()
        .store(Arc::new(InMemoryCanvasStore::new()))
        .bus(Arc::new(InMemoryEventBus::new()))
        .id_gen(Arc::new(SeqIdGen::new()))
        .server(Arc::new(NoopServer::new("http://127.0.0.1:0")))
        .build()
        .expect("all ports")
}

async fn spawn_app(kernel: Kernel) -> SocketAddr {
    let app = build_router(AppState::new(kernel));
    let listener = tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))
        .await
        .expect("bind ephemeral");
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.ok();
    });
    addr
}

// ---------- happy paths ----------

#[tokio::test]
async fn index_serves_dark_canvas_html() {
    let addr = spawn_app(test_kernel()).await;
    let res = reqwest::get(format!("http://{addr}/")).await.unwrap();
    assert_eq!(res.status(), 200);
    let ct = res
        .headers()
        .get("content-type")
        .map(|v| v.to_str().unwrap_or("").to_string())
        .unwrap_or_default();
    assert!(ct.starts_with("text/html"), "content-type={ct}");
    let body = res.text().await.unwrap();
    assert!(body.contains("vauban — canvas"));
    assert!(body.contains("#0f0f10"), "dark mode background missing");
    assert!(body.contains("/api/canvas/watch"));
}

#[tokio::test]
async fn emit_then_get_canvas_roundtrip() {
    let kernel = test_kernel();
    let addr = spawn_app(kernel.clone()).await;
    let path = "doc.canvas.json";

    // POST /api/canvas/emit with one node.
    let client = reqwest::Client::new();
    let body = json!({
        "canvas_path": path,
        "snapshot": {
            "items": [
                { "kind": "node", "id": "n1", "label": "x" }
            ]
        }
    });
    let res = client
        .post(format!("http://{addr}/api/canvas/emit"))
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    let outcome: serde_json::Value = res.json().await.unwrap();
    assert_eq!(outcome["applied"], json!(["n1"]));

    // GET /api/canvas?path=… returns the state.
    let res = client
        .get(format!("http://{addr}/api/canvas?path={path}"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    let state: CanvasState = res.json().await.unwrap();
    assert_eq!(state.items.len(), 1);
    assert_eq!(state.items[0].id(), "n1");
}

#[tokio::test]
async fn annotate_returns_created_id() {
    let kernel = test_kernel();
    let addr = spawn_app(kernel.clone()).await;
    let path = "doc.canvas.json";

    // Seed with a node so the annotation has a target.
    kernel
        .execute(
            Command::EmitCanvas {
                canvas_path: Some(path.into()),
                snapshot: CanvasSnapshot {
                    items: vec![CanvasItem::Node {
                        id: "n1".into(),
                        label: "x".into(),
                        style: None,
                    }],
                },
            },
            anon(),
        )
        .unwrap();

    let client = reqwest::Client::new();
    let body = json!({
        "canvas_path": path,
        "target_id": "n1",
        "text": "ping",
    });
    let res = client
        .post(format!("http://{addr}/api/canvas/annotate"))
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    let v: serde_json::Value = res.json().await.unwrap();
    let id = v["id"].as_str().expect("id present");
    assert!(id.starts_with("ann-"), "got id: {id}");
}

#[tokio::test]
async fn serve_canvas_reports_url_via_port() {
    let addr = spawn_app(test_kernel()).await;
    let client = reqwest::Client::new();
    let body = json!({ "canvas_path": "doc.canvas.json", "port": null });
    let res = client
        .post(format!("http://{addr}/api/canvas/serve"))
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    let v: serde_json::Value = res.json().await.unwrap();
    let url = v["url"].as_str().expect("url present");
    assert!(url.starts_with("http"), "got url: {url}");
}

#[tokio::test]
async fn apply_user_edit_returns_ok() {
    let kernel = test_kernel();
    let addr = spawn_app(kernel.clone()).await;
    let path = "doc.canvas.json";

    kernel
        .execute(
            Command::EmitCanvas {
                canvas_path: Some(path.into()),
                snapshot: CanvasSnapshot {
                    items: vec![CanvasItem::Node {
                        id: "n1".into(),
                        label: "x".into(),
                        style: None,
                    }],
                },
            },
            anon(),
        )
        .unwrap();

    let edit = UserEdit {
        item_id: "n1".into(),
        field: "label".into(),
        value: json!("y"),
        owner: OwnerKind::User,
    };
    let body = json!({ "canvas_path": path, "edit": edit });
    let client = reqwest::Client::new();
    let res = client
        .post(format!("http://{addr}/api/canvas/apply_user_edit"))
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    let v: serde_json::Value = res.json().await.unwrap();
    assert_eq!(v["ok"], json!(true));
}

#[tokio::test]
async fn pin_item_persists_position_and_emits_pin_op() {
    let kernel = test_kernel();
    let path = "doc.canvas.json";

    // Seed one node so the pin target exists.
    kernel
        .execute(
            Command::EmitCanvas {
                canvas_path: Some(path.into()),
                snapshot: CanvasSnapshot {
                    items: vec![CanvasItem::Node {
                        id: "n1".into(),
                        label: "x".into(),
                        style: None,
                    }],
                },
            },
            anon(),
        )
        .unwrap();

    // Subscribe before pinning so we observe the broadcast.
    let rx = kernel.subscribe(path.into(), anon()).unwrap();

    let addr = spawn_app(kernel.clone()).await;
    let client = reqwest::Client::new();
    let res = client
        .post(format!("http://{addr}/api/canvas/pin"))
        .json(&json!({
            "canvas_path": path,
            "item_id": "n1",
            "x": 240.5,
            "y": 120.0
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    let v: serde_json::Value = res.json().await.unwrap();
    assert_eq!(v["ok"], json!(true));

    // Drain: snapshot, then patch with our pin op.
    let initial = rx.recv_timeout(Duration::from_millis(500)).unwrap();
    assert!(matches!(initial, WatchEvent::Snapshot { .. }));
    let next = rx.recv_timeout(Duration::from_millis(500)).unwrap();
    match next {
        WatchEvent::Patch { ops } => {
            assert_eq!(ops.len(), 1, "exactly one pin op expected");
            match &ops[0] {
                vauban_contract::canvas::PatchOp::Pin { id, x, y } => {
                    assert_eq!(id, "n1");
                    assert_eq!(*x, 240.5);
                    assert_eq!(*y, 120.0);
                }
                other => panic!("expected Pin op, got {other:?}"),
            }
        }
        other => panic!("expected Patch, got {other:?}"),
    }
}

#[tokio::test]
async fn pin_item_missing_node_returns_404() {
    let kernel = test_kernel();
    let path = "doc.canvas.json";

    kernel
        .execute(
            Command::EmitCanvas {
                canvas_path: Some(path.into()),
                snapshot: CanvasSnapshot {
                    items: vec![CanvasItem::Node {
                        id: "n1".into(),
                        label: "x".into(),
                        style: None,
                    }],
                },
            },
            anon(),
        )
        .unwrap();

    let addr = spawn_app(kernel.clone()).await;
    let client = reqwest::Client::new();
    let res = client
        .post(format!("http://{addr}/api/canvas/pin"))
        .json(&json!({
            "canvas_path": path,
            "item_id": "missing-id",
            "x": 0.0,
            "y": 0.0
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 404);
}

#[tokio::test]
async fn watch_canvas_sse_delivers_snapshot_and_patch() {
    let kernel = test_kernel();
    let path = "doc.canvas.json";

    // Seed the canvas so WatchCanvas does not 404.
    kernel
        .execute(
            Command::EmitCanvas {
                canvas_path: Some(path.into()),
                snapshot: CanvasSnapshot {
                    items: vec![CanvasItem::Node {
                        id: "n1".into(),
                        label: "x".into(),
                        style: None,
                    }],
                },
            },
            anon(),
        )
        .unwrap();

    let addr = spawn_app(kernel.clone()).await;
    let client = reqwest::Client::new();
    let res = client
        .get(format!("http://{addr}/api/canvas/watch?path={path}"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    let ct = res
        .headers()
        .get("content-type")
        .map(|v| v.to_str().unwrap_or("").to_string())
        .unwrap_or_default();
    assert!(ct.starts_with("text/event-stream"), "ct={ct}");

    let mut stream = res.bytes_stream();

    // Wait for forwarder to attach + read the initial Snapshot frame.
    tokio::time::sleep(Duration::from_millis(50)).await;

    // Trigger a patch by re-emitting (id n1 unchanged → no applied; we
    // need a different shape so emit a new node n2).
    kernel
        .execute(
            Command::EmitCanvas {
                canvas_path: Some(path.into()),
                snapshot: CanvasSnapshot {
                    items: vec![
                        CanvasItem::Node {
                            id: "n1".into(),
                            label: "x".into(),
                            style: None,
                        },
                        CanvasItem::Node {
                            id: "n2".into(),
                            label: "y".into(),
                            style: None,
                        },
                    ],
                },
            },
            anon(),
        )
        .unwrap();

    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    let mut buf = String::new();
    let mut snapshot_seen = false;
    let mut patch_seen = false;
    while tokio::time::Instant::now() < deadline && (!snapshot_seen || !patch_seen) {
        let chunk =
            tokio::time::timeout(deadline - tokio::time::Instant::now(), stream.next()).await;
        let Ok(Some(Ok(bytes))) = chunk else { break };
        buf.push_str(&String::from_utf8_lossy(&bytes));
        // SSE frames are separated by `\n\n`. Inspect each completed frame.
        while let Some(idx) = buf.find("\n\n") {
            let frame = buf[..idx].to_string();
            buf.drain(..idx + 2);
            for line in frame.lines() {
                if let Some(payload) = line.strip_prefix("data:") {
                    let payload = payload.trim_start();
                    if let Ok(ev) = serde_json::from_str::<WatchEvent>(payload) {
                        match ev {
                            WatchEvent::Snapshot { .. } => snapshot_seen = true,
                            WatchEvent::Patch { .. } => patch_seen = true,
                        }
                    }
                }
            }
        }
    }

    assert!(snapshot_seen, "expected initial WatchEvent::Snapshot");
    assert!(patch_seen, "expected WatchEvent::Patch after re-emit");
}

// ---------- error variant → status code mapping ----------

#[test]
fn error_variant_to_http_status_map_is_exhaustive() {
    // One assertion per Error + CanvasError variant — proves each has a
    // defined status code. Drift (new variant without a mapping) breaks
    // here as a compile warning or panic, per status_for's match arm.
    assert_eq!(
        status_for(&Error::NotFound("x".into())),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        status_for(&Error::InvalidInput("x".into())),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        status_for(&Error::Storage("x".into())),
        StatusCode::INTERNAL_SERVER_ERROR
    );
    assert_eq!(
        status_for(&Error::Internal("x".into())),
        StatusCode::INTERNAL_SERVER_ERROR
    );
    assert_eq!(
        status_for(&Error::from(CanvasError::NotFound("p".into()))),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        status_for(&Error::from(CanvasError::TargetNotFound("n1".into()))),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        status_for(&Error::from(CanvasError::SchemaMismatch {
            expected: 1,
            found: 2
        })),
        StatusCode::CONFLICT
    );
    assert_eq!(
        status_for(&Error::from(CanvasError::ValidationFailed("bad".into()))),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        status_for(&Error::from(CanvasError::Io("disk".into()))),
        StatusCode::INTERNAL_SERVER_ERROR
    );
}

#[tokio::test]
async fn get_canvas_missing_returns_404() {
    let addr = spawn_app(test_kernel()).await;
    let res = reqwest::get(format!("http://{addr}/api/canvas?path=ghost.canvas.json"))
        .await
        .unwrap();
    assert_eq!(res.status(), 404);
}

#[tokio::test]
async fn watch_canvas_missing_returns_404() {
    let addr = spawn_app(test_kernel()).await;
    let res = reqwest::get(format!(
        "http://{addr}/api/canvas/watch?path=ghost.canvas.json"
    ))
    .await
    .unwrap();
    assert_eq!(res.status(), 404);
}

#[tokio::test]
async fn annotate_missing_target_returns_404() {
    let kernel = test_kernel();
    let addr = spawn_app(kernel.clone()).await;
    let path = "doc.canvas.json";
    // Empty canvas — annotate target won't resolve.
    kernel
        .execute(
            Command::EmitCanvas {
                canvas_path: Some(path.into()),
                snapshot: CanvasSnapshot { items: vec![] },
            },
            anon(),
        )
        .unwrap();
    let client = reqwest::Client::new();
    let body = json!({
        "canvas_path": path,
        "target_id": "ghost",
        "text": "x",
    });
    let res = client
        .post(format!("http://{addr}/api/canvas/annotate"))
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 404);
}

#[tokio::test]
async fn emit_validation_failure_returns_400() {
    let addr = spawn_app(test_kernel()).await;
    let client = reqwest::Client::new();
    // Edge endpoint not in snapshot → ValidationFailed.
    let body = json!({
        "canvas_path": "doc.canvas.json",
        "snapshot": {
            "items": [
                { "kind": "edge", "id": "e1", "from": "ghost", "to": "ghost2" }
            ]
        }
    });
    let res = client
        .post(format!("http://{addr}/api/canvas/emit"))
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 400);
}

#[tokio::test]
async fn schema_mismatch_returns_409() {
    use vauban_contract::canvas::{CanvasFile, LayoutSidecar, OwnerMap, Touched, View};

    // Preload the in-memory store with an incompatible schema_version.
    let store = Arc::new(InMemoryCanvasStore::new());
    store.preload(
        Some("doc.canvas.json"),
        CanvasFile {
            schema_version: 999,
            owner_map: OwnerMap::new(),
            items: vec![],
        },
        LayoutSidecar {
            schema_version: 999,
            pins: Default::default(),
            view: View::default(),
            touch_flags: Touched::new(),
        },
    );
    let kernel = Kernel::builder()
        .store(store)
        .bus(Arc::new(InMemoryEventBus::new()))
        .id_gen(Arc::new(SeqIdGen::new()))
        .server(Arc::new(NoopServer::new("http://127.0.0.1:0")))
        .build()
        .unwrap();

    let addr = spawn_app(kernel).await;
    let res = reqwest::get(format!("http://{addr}/api/canvas?path=doc.canvas.json"))
        .await
        .unwrap();
    assert_eq!(res.status(), 409);
}

#[tokio::test]
async fn store_io_failure_returns_500() {
    let store = Arc::new(InMemoryCanvasStore::new());
    store.inject_error(CanvasError::Io("disk on fire".into()));
    let kernel = Kernel::builder()
        .store(store)
        .bus(Arc::new(InMemoryEventBus::new()))
        .id_gen(Arc::new(SeqIdGen::new()))
        .server(Arc::new(NoopServer::new("http://127.0.0.1:0")))
        .build()
        .unwrap();

    let addr = spawn_app(kernel).await;
    let res = reqwest::get(format!("http://{addr}/api/canvas?path=doc.canvas.json"))
        .await
        .unwrap();
    assert_eq!(res.status(), 500);
}

// ---------- binary-level checks ----------

#[tokio::test]
async fn port_in_use_exits_with_clear_message() {
    // hold a real port
    let held = std::net::TcpListener::bind("127.0.0.1:0").expect("bind held");
    let port = held.local_addr().unwrap().port();
    let exe = env!("CARGO_BIN_EXE_vauban-server");

    let out = tokio::task::spawn_blocking(move || {
        std::process::Command::new(exe)
            .args(["--port", &port.to_string(), "--host", "127.0.0.1"])
            .stderr(Stdio::piped())
            .stdout(Stdio::piped())
            .output()
            .expect("spawn vauban-server")
    })
    .await
    .unwrap();

    drop(held);

    assert!(!out.status.success(), "expected nonzero exit");
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(
        stderr.contains(&format!("port {port} in use")),
        "stderr missing 'port {port} in use': {stderr}"
    );
}

#[test]
fn schema_matches_contract() {
    let committed = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("api-schema.json"),
    )
    .expect("read server/api-schema.json");
    let committed: serde_json::Value = serde_json::from_str(&committed).unwrap();
    let live = vauban_server::schema::build_schema();
    assert_eq!(
        committed, live,
        "api-schema.json out of date — run: cargo run --bin gen-schema -p vauban-server > server/api-schema.json"
    );
}
