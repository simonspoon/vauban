//! Axum route handlers. One route per Command.
//!
//! Transport only:
//!   1. Build Command from request (+ default Principal).
//!   2. Call Kernel::execute / Kernel::subscribe.
//!   3. Serialize Result via contract serde and respond.
//!
//! No business logic. Error mapping lives in [`crate::error`].

use axum::extract::State;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Response};
use axum::Json;
use futures::stream::Stream;
use std::convert::Infallible;

use vauban_contract::diagram::DiagramSummary;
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

/// `GET /api/diagrams` — `Command::ListDiagrams` → JSON Vec<DiagramSummary>.
pub async fn list_diagrams(
    State(app): State<AppState>,
) -> Result<Json<Vec<DiagramSummary>>, ApiError> {
    let payload = app
        .kernel
        .execute(Command::ListDiagrams, principal::anonymous())
        .map_err(ApiError::from)?;
    match payload {
        Payload::DiagramList(rows) => Ok(Json(rows)),
        other => Err(ApiError::from(vauban_contract::Error::Internal(format!(
            "unexpected payload for ListDiagrams: {other:?}"
        )))),
    }
}

/// `GET /events` — SSE feed of DiagramEvent.
///
/// Wraps `Command::WatchDiagram { id: None }` (all diagrams). Each bus
/// event is serialized via contract serde and emitted as an SSE `message`.
/// Keep-alive ping every 15s so reverse proxies do not drop the stream.
pub async fn events(State(app): State<AppState>) -> Response {
    match sse_stream(app.kernel.clone()) {
        Ok(stream) => Sse::new(wrap_events(stream))
            .keep_alive(KeepAlive::default())
            .into_response(),
        Err(e) => ApiError::from(e).into_response(),
    }
}

fn wrap_events<S>(stream: S) -> impl Stream<Item = Result<Event, Infallible>>
where
    S: Stream<Item = vauban_contract::diagram::DiagramEvent>,
{
    use futures::StreamExt;
    stream.map(|ev| {
        let json = serde_json::to_string(&ev).unwrap_or_else(|_| "{}".into());
        Ok(Event::default().data(json))
    })
}
