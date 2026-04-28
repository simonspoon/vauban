//! Server skin library. Exposes [`build_router`] + [`AppState`] so binaries
//! and tests share the same wiring.
//!
//! Contract pinned at FROZEN_CONTRACT_REF
//! (sha=6c069cad4c75882ee75d2cfa4c64edfedfff89e8 version=0.1.0).
//!
//! Orokin rule: transport only. No business logic in handlers.

pub mod assets;
pub mod error;
pub mod principal;
pub mod routes;
pub mod schema;
pub mod server_adapter;
pub mod sse;

use axum::routing::{get, post};
use axum::Router;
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

/// Build the axum router. One route per Command variant per protocol §2.e.
///
///   `GET  /`                            static dark-mode viewer
///   `GET  /api/canvas`                  Command::GetCanvas
///   `POST /api/canvas/emit`             Command::EmitCanvas
///   `POST /api/canvas/annotate`         Command::Annotate
///   `POST /api/canvas/serve`            Command::ServeCanvas
///   `GET  /api/canvas/watch`            Command::WatchCanvas (SSE)
///   `POST /api/canvas/apply_user_edit`  Command::ApplyUserEdit
///   `POST /api/canvas/pin`              Command::PinItem
pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/", get(routes::index))
        .route("/api/canvas", get(routes::get_canvas))
        .route("/api/canvas/emit", post(routes::emit_canvas))
        .route("/api/canvas/annotate", post(routes::annotate))
        .route("/api/canvas/serve", post(routes::serve_canvas))
        .route("/api/canvas/watch", get(routes::watch_canvas))
        .route("/api/canvas/apply_user_edit", post(routes::apply_user_edit))
        .route("/api/canvas/pin", post(routes::pin_item))
        .with_state(state)
}
