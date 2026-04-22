//! Command enum. One variant per feature.
//!
//! Shape rules:
//!   Command    — sync request/response (default)
//!   Stream     — long-lived, emits events
//!   Subscribe  — reactive event feed
//!
//! Escape hatches declared in separate enums when needed.

use serde::{Deserialize, Serialize};

use crate::diagram::DiagramId;

/// Top-level Command enum. Every feature adds one or more variants.
///
/// ```
/// use vauban_contract::Command;
/// use vauban_contract::diagram::DiagramId;
///
/// let c = Command::CreateDiagram {
///     source: "graph TD; A-->B".into(),
///     title: Some("flowchart".into()),
/// };
/// // Serializes as: {"kind":"create_diagram","source":"...","title":"flowchart"}
/// let json = serde_json::to_string(&c).unwrap();
/// assert!(json.contains("\"kind\":\"create_diagram\""));
///
/// let w = Command::WatchDiagram { id: Some(DiagramId("abc12345".into())) };
/// let _ = serde_json::to_string(&w).unwrap();
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Command {
    /// Placeholder. Kept as a health-check target. Replace or retire at
    /// discretion of later features.
    Ping,

    /// Create a new diagram from mermaid source. Writes to the diagram store
    /// and publishes a `DiagramEvent::Created` on the bus.
    ///
    /// Errors: `DiagramError::InvalidSyntax`, `DiagramError::StoreError`.
    CreateDiagram {
        /// Mermaid source text.
        source: String,
        /// Optional human title. Auto-derive is deferred (see SPEC).
        title: Option<String>,
    },

    /// Update an existing diagram. Bumps version. Publishes
    /// `DiagramEvent::Updated`. Last-write-wins — no conflict resolution.
    ///
    /// Errors: `DiagramError::NotFound`, `DiagramError::InvalidSyntax`,
    /// `DiagramError::StoreError`.
    UpdateDiagram {
        id: DiagramId,
        source: String,
        title: Option<String>,
    },

    /// List all diagrams as summaries (no source body).
    ///
    /// Errors: `DiagramError::StoreError`.
    ListDiagrams,

    /// Subscribe to diagram events. `id = Some(_)` scopes to one diagram;
    /// `id = None` streams events for all diagrams.
    ///
    /// Shape: subscribe. Returns `Stream<DiagramEvent>` via core's
    /// subscription entry point (not via `execute`).
    ///
    /// Errors: `DiagramError::NotFound` (only when `id = Some(_)` and the
    /// target is unknown), `DiagramError::StoreError`.
    WatchDiagram {
        id: Option<DiagramId>,
    },
}
