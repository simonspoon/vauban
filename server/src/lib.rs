//! Server skin library. Exposes [`build_router`] + [`AppState`] so binaries
//! and tests share the same wiring.
//!
//! Contract pinned at FROZEN_CONTRACT_REF
//! (sha=bb9919d0dee8f0b9ebd161d930e9cec60f52f2b1 version=0.1.0).
//!
//! Orokin rule: transport only. No business logic in handlers.

pub mod assets;
pub mod error;
pub mod principal;
pub mod routes;
pub mod schema;
pub mod sse;

use axum::{routing::get, Router};
use vauban_core::Kernel;

/// Shared state handed to every handler. Cheap to clone (Arc inside Kernel).
#[derive(Clone)]
pub struct AppState {
    pub kernel: Kernel,
}

impl AppState {
    pub fn new(kernel: Kernel) -> Self {
        Self { kernel }
    }
}

/// Build the axum router. Three routes:
///   `GET /`              — dark-mode viewer page.
///   `GET /api/diagrams`  — Command::ListDiagrams -> JSON Vec<DiagramSummary>.
///   `GET /events`        — SSE feed of DiagramEvent (Command::WatchDiagram).
pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/", get(routes::index))
        .route("/api/diagrams", get(routes::list_diagrams))
        .route("/events", get(routes::events))
        .with_state(state)
}
