//! Command enum. One variant per feature.
//!
//! Shape rules:
//!   Command    — sync request/response (default)
//!   Stream     — long-lived, emits events
//!   Subscribe  — reactive event feed
//!
//! Escape hatches declared in separate enums when needed.

use serde::{Deserialize, Serialize};

use crate::canvas::{AnnotationAnchor, CanvasSnapshot, ItemId, UserEdit};

/// Top-level Command enum. Every feature adds one or more variants.
///
/// The canvas pivot replaces the legacy mermaid-render commands. Two
/// command groups, one consumer each:
///
///   * agent / cli skin  — `GetCanvas`, `EmitCanvas`, `Annotate`
///   * viewer / server   — `ServeCanvas`, `WatchCanvas`, `ApplyUserEdit`
///
/// `WatchCanvas` is shape `subscribe` and is dispatched via core's
/// subscription entry, not via `execute`. All others are sync request /
/// response.
///
/// ```
/// use vauban_contract::Command;
/// use vauban_contract::canvas::CanvasSnapshot;
///
/// let c = Command::EmitCanvas {
///     canvas_path: Some("doc.canvas.json".into()),
///     snapshot: CanvasSnapshot { items: vec![] },
/// };
/// let json = serde_json::to_string(&c).unwrap();
/// assert!(json.contains("\"kind\":\"emit_canvas\""));
///
/// let g = Command::GetCanvas { canvas_path: None };
/// let _ = serde_json::to_string(&g).unwrap();
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Command {
    /// Placeholder. Kept as a health-check target. Replace or retire at
    /// the discretion of later features.
    Ping,

    /// Read full canvas state (items + ownership + user-touched flags).
    ///
    /// Shape: command. Returns `canvas::CanvasState`.
    ///
    /// `canvas_path = None` selects scratch mode (in-memory, save-as on
    /// close).
    ///
    /// Errors: `CanvasError::NotFound`, `CanvasError::SchemaMismatch`,
    /// `CanvasError::Io`.
    GetCanvas {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        canvas_path: Option<String>,
    },

    /// Reconcile agent-owned items with the supplied snapshot.
    ///
    /// Shape: command. Returns `canvas::EmitOutcome`.
    ///
    /// Reconciliation rules:
    ///   - Agent-owned items missing from `snapshot.items` are deleted.
    ///   - User-owned items are untouched.
    ///   - Fields the user has touched on agent-owned items stay at the
    ///     user's value; the agent's intended value is reported as a
    ///     `Conflict` until the user releases the touch flag (or the
    ///     agent surfaces it explicitly).
    ///
    /// Errors: `CanvasError::SchemaMismatch`,
    /// `CanvasError::ValidationFailed`, `CanvasError::Io`.
    EmitCanvas {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        canvas_path: Option<String>,
        snapshot: CanvasSnapshot,
    },

    /// Append a single annotation to the canvas. Sugar over `EmitCanvas`
    /// for a one-line agent comment that should not perturb the rest of
    /// the canvas.
    ///
    /// Shape: command. Returns `canvas::AnnotationCreated`.
    ///
    /// Errors: `CanvasError::TargetNotFound`, `CanvasError::Io`.
    Annotate {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        canvas_path: Option<String>,
        target_id: ItemId,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        anchor: Option<AnnotationAnchor>,
    },

    /// Bind a local viewer to a canvas. Returns the base url.
    ///
    /// Shape: command. Returns `canvas::ServeStarted`.
    ///
    /// `canvas_path = None` selects scratch mode (offers save-as on close
    /// in the browser). `port = None` lets the binder pick.
    ///
    /// Errors: `CanvasError::Io`.
    ServeCanvas {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        canvas_path: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        port: Option<u16>,
    },

    /// Subscribe to canvas changes.
    ///
    /// Shape: subscribe. Returns `Stream<canvas::WatchEvent>` via core's
    /// subscribe entry point — not via `execute`.
    ///
    /// First event is always `WatchEvent::Snapshot`; subsequent events
    /// are `WatchEvent::Patch` deltas.
    ///
    /// Errors: `CanvasError::NotFound`, `CanvasError::SchemaMismatch`,
    /// `CanvasError::Io`.
    WatchCanvas { canvas_path: String },

    /// Apply one user edit to the canvas. Owner is always `user` per
    /// SPEC; the field is carried explicitly so transports can
    /// round-trip without dropping it.
    ///
    /// Shape: command. Returns `canvas::ApplyOk`.
    ///
    /// Errors: `CanvasError::NotFound`,
    /// `CanvasError::ValidationFailed`, `CanvasError::Io`.
    ApplyUserEdit { canvas_path: String, edit: UserEdit },

    /// Pin one item to a coordinate in the layout sidecar. Used by the
    /// viewer to persist user-dragged positions so moves survive page
    /// reload and propagate to other watchers via `WatchEvent::Patch`
    /// `PatchOp::Pin`.
    ///
    /// Shape: command. Returns `canvas::ApplyOk`.
    ///
    /// Errors: `CanvasError::NotFound`, `CanvasError::Io`.
    PinItem {
        canvas_path: String,
        item_id: ItemId,
        x: f64,
        y: f64,
    },
}
