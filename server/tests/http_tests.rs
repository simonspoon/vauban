//! HTTP integration tests for the server skin.
//!
//! Strategy:
//!   - Build a Kernel with in-memory adapters per test (hermetic).
//!   - Serve `build_router` on a fresh OS-assigned port.
//!   - Exercise the routes via reqwest, plus SSE via byte stream.
//!
//! Covers:
//!   - happy path (index html, list json, sse event delivery)
//!   - port-conflict exit path (spawns the real binary)
//!   - schema drift (committed api-schema.json matches lib output)
//!   - Error variant -> HTTP status mapping (every contract Error variant)

use std::net::SocketAddr;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;
use futures::StreamExt;
use tempfile::tempdir;

use vauban_contract::diagram::{DiagramError, DiagramEvent, DiagramId};
use vauban_contract::result::PrincipalKind;
use vauban_contract::{Command, Error, Principal};
use vauban_core::adapters::memory::{
    FixedClock, InMemoryDiagramStore, InMemoryEventBus, SeqIdGen,
};
use vauban_core::Kernel;

use vauban_server::{build_router, error::status_for, AppState};

fn test_kernel() -> Kernel {
    Kernel::builder()
        .store(Arc::new(InMemoryDiagramStore::new()))
        .bus(Arc::new(InMemoryEventBus::new()))
        .clock(Arc::new(FixedClock::epoch()))
        .id_gen(Arc::new(SeqIdGen::new()))
        .build()
        .expect("all ports")
}

fn anon() -> Principal {
    Principal {
        id: "test".into(),
        kind: PrincipalKind::Human,
    }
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

#[tokio::test]
async fn index_serves_dark_viewer_html() {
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
    assert!(body.contains("vauban — live"));
    assert!(body.contains("mermaid"));
    assert!(body.contains("#sidebar"));
    assert!(body.contains("#0f0f10"), "dark mode background missing");
}

#[tokio::test]
async fn list_diagrams_happy_returns_summaries_from_core() {
    let kernel = test_kernel();
    // seed two diagrams via the real Command path
    kernel
        .execute(
            Command::CreateDiagram {
                source: "graph TD\nA-->B".into(),
                title: Some("one".into()),
            },
            anon(),
        )
        .unwrap();
    kernel
        .execute(
            Command::CreateDiagram {
                source: "graph TD\nC-->D".into(),
                title: None,
            },
            anon(),
        )
        .unwrap();

    let addr = spawn_app(kernel).await;
    let res = reqwest::get(format!("http://{addr}/api/diagrams"))
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    let rows: Vec<serde_json::Value> = res.json().await.unwrap();
    assert_eq!(rows.len(), 2);
    // Contract serde: DiagramId is transparent string; title optional.
    let ids: Vec<&str> = rows
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    assert!(ids.iter().any(|i| !i.is_empty()));
}

#[tokio::test]
async fn sse_events_deliver_updates_within_one_second() {
    let kernel = test_kernel();

    // pre-create so we have an id to update
    let created = kernel
        .execute(
            Command::CreateDiagram {
                source: "graph TD\nA-->B".into(),
                title: Some("seed".into()),
            },
            anon(),
        )
        .unwrap();
    let id = match created {
        vauban_core::Payload::DiagramCreated(c) => c.id,
        _ => panic!("wrong payload"),
    };

    let addr = spawn_app(kernel.clone()).await;

    // open SSE then push an update — must observe Updated event.
    let client = reqwest::Client::new();
    let res = client
        .get(format!("http://{addr}/events"))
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

    // give the subscribe forwarder a moment to attach.
    tokio::time::sleep(Duration::from_millis(50)).await;

    kernel
        .execute(
            Command::UpdateDiagram {
                id: id.clone(),
                source: "graph TD\nA-->C".into(),
                title: Some("seed".into()),
            },
            anon(),
        )
        .unwrap();

    let deadline = tokio::time::Instant::now() + Duration::from_secs(1);
    let mut buf = String::new();
    let mut observed: Option<DiagramEvent> = None;
    while tokio::time::Instant::now() < deadline {
        let chunk = tokio::time::timeout(
            deadline - tokio::time::Instant::now(),
            stream.next(),
        )
        .await;
        let Ok(Some(Ok(bytes))) = chunk else { break };
        buf.push_str(&String::from_utf8_lossy(&bytes));
        // SSE frames separated by blank line; data: line carries the json.
        for frame in buf.split("\n\n") {
            for line in frame.lines() {
                if let Some(payload) = line.strip_prefix("data:") {
                    let payload = payload.trim_start();
                    if let Ok(ev) =
                        serde_json::from_str::<DiagramEvent>(payload)
                    {
                        observed = Some(ev);
                    }
                }
            }
            if observed.is_some() {
                break;
            }
        }
        if observed.is_some() {
            break;
        }
    }

    let ev = observed.expect("DiagramEvent observed within 1s");
    match ev {
        DiagramEvent::Updated {
            id: got,
            source,
            version,
            ..
        } => {
            assert_eq!(got, id);
            assert_eq!(version, 2);
            assert!(source.contains("A-->C"));
        }
        other => panic!("expected Updated, got {other:?}"),
    }
}

#[tokio::test]
async fn port_in_use_exits_with_clear_message() {
    // hold a real port
    let held = std::net::TcpListener::bind("127.0.0.1:0").expect("bind held");
    let port = held.local_addr().unwrap().port();

    let dir = tempdir().unwrap();
    let exe = env!("CARGO_BIN_EXE_vauban-server");

    let out = tokio::task::spawn_blocking(move || {
        std::process::Command::new(exe)
            .args([
                "--port",
                &port.to_string(),
                "--host",
                "127.0.0.1",
                "--dir",
                dir.path().to_str().unwrap(),
            ])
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
    // Read committed schema, compare to live-built schema. Drift → fail.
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

#[test]
fn error_variant_to_http_status_map_is_exhaustive() {
    // One assertion per Error + DiagramError variant — proves each has a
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
        status_for(&Error::from(DiagramError::NotFound(DiagramId("a".into())))),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        status_for(&Error::from(DiagramError::InvalidSyntax("bad".into()))),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        status_for(&Error::from(DiagramError::StoreError("io".into()))),
        StatusCode::INTERNAL_SERVER_ERROR
    );
}

#[tokio::test]
async fn list_diagrams_store_error_maps_to_500() {
    // Build a kernel whose store always errors on list().
    use vauban_contract::diagram::DiagramSummary;
    use vauban_core::ports::{DiagramRecord, DiagramStore};

    struct FailingStore;
    impl DiagramStore for FailingStore {
        fn create(&self, _r: &DiagramRecord) -> Result<(), DiagramError> {
            Ok(())
        }
        fn update(&self, _r: &DiagramRecord) -> Result<(), DiagramError> {
            Ok(())
        }
        fn get(&self, id: &DiagramId) -> Result<DiagramRecord, DiagramError> {
            Err(DiagramError::NotFound(id.clone()))
        }
        fn exists(&self, _id: &DiagramId) -> Result<bool, DiagramError> {
            Ok(false)
        }
        fn list(&self) -> Result<Vec<DiagramSummary>, DiagramError> {
            Err(DiagramError::StoreError("disk on fire".into()))
        }
    }

    let kernel = Kernel::builder()
        .store(Arc::new(FailingStore))
        .bus(Arc::new(InMemoryEventBus::new()))
        .clock(Arc::new(FixedClock::epoch()))
        .id_gen(Arc::new(SeqIdGen::new()))
        .build()
        .unwrap();

    let addr = spawn_app(kernel).await;
    let res = reqwest::get(format!("http://{addr}/api/diagrams"))
        .await
        .unwrap();
    assert_eq!(res.status(), 500);
}
