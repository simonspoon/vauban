//! Axum route handlers. One route per Command variant.
//!
//! Transport only:
//!   1. Build Command from request (+ default Principal).
//!   2. Call Kernel::execute / Kernel::subscribe.
//!   3. Serialize Result via contract serde and respond.
//!
//! No business logic. Error mapping lives in [`crate::error`].
//!
//! Route table (one per Command):
//!   `GET  /`                          static dark-mode viewer
//!   `GET  /api/canvas`                Command::GetCanvas
//!   `POST /api/canvas/emit`           Command::EmitCanvas
//!   `POST /api/canvas/annotate`       Command::Annotate
//!   `POST /api/canvas/serve`          Command::ServeCanvas
//!   `GET  /api/canvas/watch`          Command::WatchCanvas (SSE)
//!   `POST /api/canvas/apply_user_edit` Command::ApplyUserEdit
//!   `POST /api/canvas/pin`            Command::PinItem

use axum::extract::{Query, State};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Response};
use axum::Json;
use futures::stream::Stream;
use serde::Deserialize;
use std::convert::Infallible;

use vauban_contract::canvas::{
    AnnotationAnchor, AnnotationCreated, ApplyOk, CanvasSnapshot, CanvasState, EmitOutcome, ItemId,
    ServeStarted, UserEdit,
};
use vauban_contract::Command;
use vauban_core::Payload;

use crate::assets;
use crate::error::ApiError;
use crate::principal;
use crate::sse::sse_stream;
use crate::AppState;

/// `GET /` — serve the static dark-mode viewer.
pub async fn index() -> Html<&'static str> {
    Html(assets::INDEX_HTML)
}

// ---------- GetCanvas ----------

#[derive(Debug, Deserialize)]
pub struct GetCanvasQuery {
    /// Omit for scratch slot.
    #[serde(default)]
    pub path: Option<String>,
}

/// `GET /api/canvas?path=...` — `Command::GetCanvas` → `CanvasState`.
pub async fn get_canvas(
    State(app): State<AppState>,
    Query(q): Query<GetCanvasQuery>,
) -> Result<Json<CanvasState>, ApiError> {
    let cmd = Command::GetCanvas {
        canvas_path: q.path,
    };
    let payload = app
        .kernel
        .execute(cmd, principal::anonymous())
        .map_err(ApiError::from)?;
    match payload {
        Payload::CanvasState(s) => Ok(Json(s)),
        other => Err(ApiError::from(unexpected("GetCanvas", &other))),
    }
}

// ---------- EmitCanvas ----------

#[derive(Debug, Deserialize)]
pub struct EmitCanvasReq {
    /// Omit for scratch slot.
    #[serde(default)]
    pub canvas_path: Option<String>,
    pub snapshot: CanvasSnapshot,
}

/// `POST /api/canvas/emit` — `Command::EmitCanvas` → `EmitOutcome`.
pub async fn emit_canvas(
    State(app): State<AppState>,
    Json(req): Json<EmitCanvasReq>,
) -> Result<Json<EmitOutcome>, ApiError> {
    let cmd = Command::EmitCanvas {
        canvas_path: req.canvas_path,
        snapshot: req.snapshot,
    };
    let payload = app
        .kernel
        .execute(cmd, principal::anonymous())
        .map_err(ApiError::from)?;
    match payload {
        Payload::EmitOutcome(o) => Ok(Json(o)),
        other => Err(ApiError::from(unexpected("EmitCanvas", &other))),
    }
}

// ---------- Annotate ----------

#[derive(Debug, Deserialize)]
pub struct AnnotateReq {
    /// Omit for scratch slot.
    #[serde(default)]
    pub canvas_path: Option<String>,
    pub target_id: ItemId,
    pub text: String,
    #[serde(default)]
    pub anchor: Option<AnnotationAnchor>,
}

/// `POST /api/canvas/annotate` — `Command::Annotate` → `AnnotationCreated`.
pub async fn annotate(
    State(app): State<AppState>,
    Json(req): Json<AnnotateReq>,
) -> Result<Json<AnnotationCreated>, ApiError> {
    let cmd = Command::Annotate {
        canvas_path: req.canvas_path,
        target_id: req.target_id,
        text: req.text,
        anchor: req.anchor,
    };
    let payload = app
        .kernel
        .execute(cmd, principal::anonymous())
        .map_err(ApiError::from)?;
    match payload {
        Payload::AnnotationCreated(a) => Ok(Json(a)),
        other => Err(ApiError::from(unexpected("Annotate", &other))),
    }
}

// ---------- ServeCanvas ----------

#[derive(Debug, Deserialize)]
pub struct ServeCanvasReq {
    /// Omit for scratch slot.
    #[serde(default)]
    pub canvas_path: Option<String>,
    /// Ignored by the running viewer — process is already bound.
    #[serde(default)]
    pub port: Option<u16>,
}

/// `POST /api/canvas/serve` — `Command::ServeCanvas` → `ServeStarted`.
///
/// The viewer process is already bound; this route reports its current
/// URL via the `Server` port adapter. `canvas_path` and `port` from the
/// request body are forwarded to the port (recorded on the adapter), but
/// the running listener is not rebound — that is a binary-startup concern.
pub async fn serve_canvas(
    State(app): State<AppState>,
    Json(req): Json<ServeCanvasReq>,
) -> Result<Json<ServeStarted>, ApiError> {
    let cmd = Command::ServeCanvas {
        canvas_path: req.canvas_path,
        port: req.port,
    };
    let payload = app
        .kernel
        .execute(cmd, principal::anonymous())
        .map_err(ApiError::from)?;
    match payload {
        Payload::ServeStarted(s) => Ok(Json(s)),
        other => Err(ApiError::from(unexpected("ServeCanvas", &other))),
    }
}

// ---------- WatchCanvas (SSE) ----------

#[derive(Debug, Deserialize)]
pub struct WatchCanvasQuery {
    pub path: String,
}

/// `GET /api/canvas/watch?path=...` — `Command::WatchCanvas` → SSE stream
/// of `WatchEvent`. First event is always `WatchEvent::Snapshot`; bus
/// events follow.
///
/// Streaming convention per SPEC: SSE. Keep-alive ping every 15s so
/// reverse proxies do not drop the stream.
pub async fn watch_canvas(
    State(app): State<AppState>,
    Query(q): Query<WatchCanvasQuery>,
) -> Response {
    match sse_stream(app.kernel.clone(), q.path) {
        Ok(stream) => Sse::new(wrap_events(stream))
            .keep_alive(KeepAlive::default())
            .into_response(),
        Err(e) => ApiError::from(e).into_response(),
    }
}

fn wrap_events<S>(stream: S) -> impl Stream<Item = Result<Event, Infallible>>
where
    S: Stream<Item = vauban_contract::canvas::WatchEvent>,
{
    use futures::StreamExt;
    stream.map(|ev| {
        let json = serde_json::to_string(&ev).unwrap_or_else(|_| "{}".into());
        Ok(Event::default().data(json))
    })
}

// ---------- ApplyUserEdit ----------

#[derive(Debug, Deserialize)]
pub struct ApplyUserEditReq {
    pub canvas_path: String,
    pub edit: UserEdit,
}

/// `POST /api/canvas/apply_user_edit` — `Command::ApplyUserEdit` → `ApplyOk`.
pub async fn apply_user_edit(
    State(app): State<AppState>,
    Json(req): Json<ApplyUserEditReq>,
) -> Result<Json<ApplyOk>, ApiError> {
    let cmd = Command::ApplyUserEdit {
        canvas_path: req.canvas_path,
        edit: req.edit,
    };
    let payload = app
        .kernel
        .execute(cmd, principal::anonymous())
        .map_err(ApiError::from)?;
    match payload {
        Payload::ApplyOk(a) => Ok(Json(a)),
        other => Err(ApiError::from(unexpected("ApplyUserEdit", &other))),
    }
}

// ---------- PinItem ----------

#[derive(Debug, Deserialize)]
pub struct PinItemReq {
    pub canvas_path: String,
    pub item_id: ItemId,
    pub x: f64,
    pub y: f64,
}

/// `POST /api/canvas/pin` — `Command::PinItem` → `ApplyOk`.
///
/// Persists a user-pinned coordinate to the layout sidecar and broadcasts
/// `PatchOp::Pin` via the bus so other watchers track the move.
pub async fn pin_item(
    State(app): State<AppState>,
    Json(req): Json<PinItemReq>,
) -> Result<Json<ApplyOk>, ApiError> {
    let cmd = Command::PinItem {
        canvas_path: req.canvas_path,
        item_id: req.item_id,
        x: req.x,
        y: req.y,
    };
    let payload = app
        .kernel
        .execute(cmd, principal::anonymous())
        .map_err(ApiError::from)?;
    match payload {
        Payload::ApplyOk(a) => Ok(Json(a)),
        other => Err(ApiError::from(unexpected("PinItem", &other))),
    }
}

// ---------- helpers ----------

fn unexpected(cmd: &str, payload: &Payload) -> vauban_contract::Error {
    vauban_contract::Error::Internal(format!("unexpected payload for {cmd}: {payload:?}"))
}
