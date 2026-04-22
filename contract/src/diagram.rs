//! Diagram types for the live diagram viewer feature.
//!
//! Scope: mermaid diagram documents, live-viewed through the server skin.
//! An agent creates / updates a diagram via the cli skin; humans watch it
//! render live in a browser. Contract lives here; behaviour lives in core.
//!
//! Pure types. No logic. No io.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Opaque diagram identifier. Base36 8-char slug in practice, but contract
/// does not validate — id generation is a core concern (see `IdGen` port).
///
/// ```
/// use vauban_contract::diagram::DiagramId;
/// let id = DiagramId("abc12345".to_string());
/// assert_eq!(id.as_str(), "abc12345");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DiagramId(pub String);

impl DiagramId {
    /// Borrow inner string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for DiagramId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Epoch millis timestamp. Transport-agnostic; skins format for display.
///
/// ```
/// use vauban_contract::diagram::Timestamp;
/// let ts = Timestamp(1_700_000_000_000);
/// assert_eq!(ts.as_millis(), 1_700_000_000_000);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Timestamp(pub i64);

impl Timestamp {
    /// Unix epoch milliseconds.
    pub fn as_millis(&self) -> i64 {
        self.0
    }
}

/// Result of `Command::CreateDiagram`. Initial version is always 1.
///
/// ```
/// use vauban_contract::diagram::{DiagramCreated, DiagramId, Timestamp};
/// let created = DiagramCreated {
///     id: DiagramId("abc12345".into()),
///     created_at: Timestamp(1_700_000_000_000),
/// };
/// assert_eq!(created.id.as_str(), "abc12345");
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagramCreated {
    pub id: DiagramId,
    pub created_at: Timestamp,
}

/// Result of `Command::UpdateDiagram`. `version` bumps by 1 per update.
///
/// ```
/// use vauban_contract::diagram::{DiagramUpdated, DiagramId, Timestamp};
/// let updated = DiagramUpdated {
///     id: DiagramId("abc12345".into()),
///     version: 2,
///     updated_at: Timestamp(1_700_000_001_000),
/// };
/// assert_eq!(updated.version, 2);
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagramUpdated {
    pub id: DiagramId,
    pub version: u64,
    pub updated_at: Timestamp,
}

/// Row in `Command::ListDiagrams` response. No source — summary only.
///
/// ```
/// use vauban_contract::diagram::{DiagramSummary, DiagramId, Timestamp};
/// let s = DiagramSummary {
///     id: DiagramId("abc12345".into()),
///     title: Some("flowchart".into()),
///     version: 3,
///     updated_at: Timestamp(1_700_000_002_000),
/// };
/// assert_eq!(s.title.as_deref(), Some("flowchart"));
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagramSummary {
    pub id: DiagramId,
    pub title: Option<String>,
    pub version: u64,
    pub updated_at: Timestamp,
}

/// Event emitted over a `Command::WatchDiagram` subscription.
///
/// `Created` fires when `CreateDiagram` succeeds. `Updated` fires when
/// `UpdateDiagram` succeeds. `Deleted` is reserved — v1 has no delete
/// command (see SPEC non_goals).
///
/// ```
/// use vauban_contract::diagram::{DiagramEvent, DiagramId, Timestamp};
/// let ev = DiagramEvent::Created {
///     id: DiagramId("abc12345".into()),
///     source: "graph TD; A-->B".into(),
///     title: None,
///     version: 1,
///     at: Timestamp(1_700_000_000_000),
/// };
/// match ev {
///     DiagramEvent::Created { version, .. } => assert_eq!(version, 1),
///     _ => unreachable!(),
/// }
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum DiagramEvent {
    Created {
        id: DiagramId,
        source: String,
        title: Option<String>,
        version: u64,
        at: Timestamp,
    },
    Updated {
        id: DiagramId,
        source: String,
        title: Option<String>,
        version: u64,
        at: Timestamp,
    },
}

/// Feature-specific error variants for diagram commands.
///
/// Mapped to the top-level [`crate::Error`] via `#[from]` — handlers in core
/// may return `DiagramError` and rely on `?` to widen.
///
/// ```
/// use vauban_contract::diagram::DiagramError;
/// let e = DiagramError::InvalidSyntax("unknown directive".into());
/// assert_eq!(format!("{e}"), "invalid mermaid syntax: unknown directive");
/// ```
#[derive(Debug, Clone, Error, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DiagramError {
    #[error("diagram not found: {0}")]
    NotFound(DiagramId),

    #[error("invalid mermaid syntax: {0}")]
    InvalidSyntax(String),

    #[error("store: {0}")]
    StoreError(String),
}
