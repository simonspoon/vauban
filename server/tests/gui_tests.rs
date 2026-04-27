//! GUI bundle tests for the viewer skin.
//!
//! Owned by the `gui-wire` role. Companion to `http_tests.rs` (owned by
//! the `server-wire` role) which exercises the HTTP / SSE transport.
//!
//! These tests assert that the static HTML bundle returned by `GET /`
//! satisfies the SPEC §Design contract:
//!
//!   - 4 screens are present:  canvas, empty, schema-mismatch, reconnect-banner
//!   - 5 states are wired:     loading, empty, success, degraded, error
//!   - every contract command reachable from the GUI is referenced
//!   - tldraw is the engine (per SPEC §Design: "tldraw embed in HTML
//!     shell" and §architecture: "static tldraw bundle")
//!   - happy + error paths render without server-side panic
//!   - a11y baseline holds (labels, roles, tabindex)
//!
//! No browser is spawned here; that is covered by the platform QA tool
//! (khora) per user pref. These tests guard the bundle structure so QA
//! is reliable.

use std::net::SocketAddr;
use std::sync::Arc;

use vauban_contract::canvas::{CanvasItem, CanvasSnapshot, NodeStyle};
use vauban_contract::result::PrincipalKind;
use vauban_contract::{Command, Principal};
use vauban_core::adapters::memory::{InMemoryCanvasStore, InMemoryEventBus, NoopServer, SeqIdGen};
use vauban_core::Kernel;

use vauban_server::{build_router, AppState};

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
        .expect("kernel ports")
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

async fn fetch_index(addr: SocketAddr) -> String {
    let res = reqwest::get(format!("http://{addr}/")).await.unwrap();
    assert_eq!(res.status(), 200, "GET / must succeed");
    res.text().await.unwrap()
}

// ---------- structural contract ----------

#[tokio::test]
async fn gui_bundle_declares_all_four_screens() {
    let addr = spawn_app(test_kernel()).await;
    let body = fetch_index(addr).await;
    for marker in [
        "id=\"canvas-screen\"",
        "id=\"empty-screen\"",
        "id=\"schema-screen\"",
        "id=\"error-screen\"",
        "id=\"loading-screen\"",
    ] {
        assert!(
            body.contains(marker),
            "design-spec screen marker missing: {marker}"
        );
    }
    // reconnect-banner is the 4th SPEC screen — distinct DOM node.
    assert!(
        body.contains("id=\"banner\""),
        "reconnect-banner region missing"
    );
}

#[tokio::test]
async fn gui_bundle_wires_all_five_states() {
    let addr = spawn_app(test_kernel()).await;
    let body = fetch_index(addr).await;
    for state in ["loading", "empty", "success", "degraded", "error"] {
        let marker = format!("data-state=\"{state}\"");
        assert!(
            body.contains(&marker) || body.contains(&format!("\"{state}\"")),
            "design-spec state missing: {state}"
        );
    }
    // degraded toggle lives on body so the banner can react via CSS.
    assert!(
        body.contains("data-degraded"),
        "degraded toggle attribute missing on body"
    );
}

#[tokio::test]
async fn gui_bundle_references_every_gui_command() {
    let addr = spawn_app(test_kernel()).await;
    let body = fetch_index(addr).await;
    // GetCanvas
    assert!(
        body.contains("/api/canvas?path="),
        "GetCanvas endpoint not wired"
    );
    // WatchCanvas (SSE)
    assert!(
        body.contains("/api/canvas/watch?path="),
        "WatchCanvas SSE endpoint not wired"
    );
    assert!(
        body.contains("EventSource"),
        "WatchCanvas must be consumed via EventSource"
    );
    // ApplyUserEdit
    assert!(
        body.contains("/api/canvas/apply_user_edit"),
        "ApplyUserEdit endpoint not wired"
    );
}

#[tokio::test]
async fn gui_bundle_a11y_baseline() {
    let addr = spawn_app(test_kernel()).await;
    let body = fetch_index(addr).await;
    // Status badge: live region.
    assert!(
        body.contains("role=\"status\""),
        "status badge missing role=status"
    );
    assert!(
        body.contains("aria-live=\"polite\""),
        "status badge missing aria-live"
    );
    // Reconnect banner: alert + keyboard-reachable.
    assert!(
        body.contains("role=\"alert\""),
        "reconnect banner missing role=alert"
    );
    assert!(
        body.contains("tabindex=\"0\""),
        "no focusable interactive control found"
    );
    // tldraw host carries an application role for AT.
    assert!(
        body.contains("role=\"application\""),
        "tldraw host missing role=application"
    );
    // Each screen section labelled.
    let label_count = body.matches("aria-label=").count();
    assert!(
        label_count >= 5,
        "expected ≥5 aria-label nodes (screens + status + tldraw), got {label_count}"
    );
}

// ---------- engine contract: tldraw is the canvas engine ----------

#[tokio::test]
async fn gui_bundle_uses_tldraw_engine_per_spec() {
    let addr = spawn_app(test_kernel()).await;
    let body = fetch_index(addr).await;
    // SPEC §Design: "tldraw embed in HTML shell".
    // SPEC §architecture: "static tldraw bundle".
    assert!(
        body.contains("data-engine=\"tldraw\""),
        "engine marker missing — SPEC mandates tldraw"
    );
    // tldraw mount point must be present.
    assert!(
        body.contains("id=\"tldraw-host\""),
        "tldraw host element missing"
    );
    // ESM imports must reference tldraw + react.
    assert!(
        body.contains("https://esm.sh/tldraw@2"),
        "tldraw esm import missing — engine swap incomplete"
    );
    assert!(
        body.contains("import { Tldraw"),
        "Tldraw component import missing in module script"
    );
    assert!(
        body.contains("https://esm.sh/react@18"),
        "react esm import missing — tldraw needs react"
    );
    // Stylesheet that ships with tldraw (light/dark themes etc).
    assert!(
        body.contains("https://esm.sh/tldraw@2/tldraw.css"),
        "tldraw.css link missing — canvas would render unstyled"
    );
}

#[tokio::test]
async fn gui_bundle_carries_tldraw_license_attribution() {
    // SPEC §Non-functional.licensing: "tldraw SaaS license caveat: flag
    // in README + viewer About, not v1 blocker." Verify the viewer
    // About panel is wired and carries the attribution.
    let addr = spawn_app(test_kernel()).await;
    let body = fetch_index(addr).await;
    assert!(body.contains("id=\"about-screen\""), "About panel missing");
    assert!(
        body.contains("id=\"about-toggle\""),
        "About toggle missing from header"
    );
    assert!(
        body.contains("Made with tldraw"),
        "tldraw attribution string missing from About panel"
    );
}

// ---------- happy path: load with seeded canvas ----------

#[tokio::test]
async fn happy_path_index_renders_with_canvas_and_sse_endpoints() {
    let kernel = test_kernel();
    // Seed one node so the wired endpoints would resolve in a browser.
    kernel
        .execute(
            Command::EmitCanvas {
                canvas_path: Some("doc.canvas.json".into()),
                snapshot: CanvasSnapshot {
                    items: vec![CanvasItem::Node {
                        id: "n1".into(),
                        label: "design".into(),
                        style: Some(NodeStyle::Rect),
                    }],
                },
            },
            anon(),
        )
        .unwrap();

    let addr = spawn_app(kernel).await;
    let body = fetch_index(addr).await;
    // Bundle is path-agnostic: same HTML served regardless of seeded
    // state. The browser fetches `/api/canvas?path=…` after load.
    assert!(body.contains("vauban — canvas"));
    assert!(body.contains("/api/canvas?path="));
    assert!(body.contains("/api/canvas/watch?path="));
    assert!(body.contains("/api/canvas/apply_user_edit"));
    // tldraw bridge must expose its CanvasItem mapping helpers + the
    // shape-id prefix used to round-trip ids.
    assert!(body.contains("SHAPE_PREFIX"));
    assert!(body.contains("createShapeId"));
}

// ---------- error path: schema-mismatch screen wiring ----------

#[tokio::test]
async fn error_path_schema_mismatch_screen_present_and_retryable() {
    let addr = spawn_app(test_kernel()).await;
    let body = fetch_index(addr).await;
    // Schema-mismatch panel exists with retry button.
    assert!(body.contains("id=\"schema-screen\""));
    assert!(body.contains("id=\"schema-detail\""));
    assert!(body.contains("id=\"schema-retry\""));
    // Generic-error panel parallels schema with retry.
    assert!(body.contains("id=\"error-screen\""));
    assert!(body.contains("id=\"error-detail\""));
    assert!(body.contains("id=\"error-retry\""));
    // JS routes 409 → schema-screen, other non-OK → error-screen.
    assert!(
        body.contains("res.status === 409"),
        "schema-mismatch dispatch (HTTP 409) not wired in bundle"
    );
}

// ---------- error path: reconnect banner shown on SSE drop ----------

#[tokio::test]
async fn error_path_reconnect_banner_wiring() {
    let addr = spawn_app(test_kernel()).await;
    let body = fetch_index(addr).await;
    // EventSource error handler must flip degraded + schedule reconnect.
    assert!(body.contains("setDegraded(true)"));
    assert!(body.contains("setTimeout(connect"));
    // Banner is keyboard-actionable for manual retry.
    assert!(body.contains("bannerEl.addEventListener(\"keydown\""));
}

// ---------- contract pin sanity ----------

#[tokio::test]
async fn bundle_pins_contract_ref_in_doc_comment() {
    // The bundle's source file documents the FROZEN_CONTRACT_REF so any
    // future drift is visible at the GUI layer too.
    let src = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/assets.rs"),
    )
    .expect("read assets.rs");
    assert!(
        src.contains("6c069cad4c75882ee75d2cfa4c64edfedfff89e8"),
        "assets.rs lost FROZEN_CONTRACT_REF doc pin"
    );
}
