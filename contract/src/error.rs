//! Error variants. Exhaustive. Every failure path maps to one.
//!
//! Feature-specific error types (e.g. [`crate::diagram::DiagramError`]) wrap
//! into this top-level enum via `#[from]` so core handlers can use `?`.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::diagram::DiagramError;

/// Top-level Error returned by `core::execute`.
///
/// ```
/// use vauban_contract::{Error, diagram::DiagramError};
/// let e: Error = DiagramError::InvalidSyntax("bad token".into()).into();
/// assert!(matches!(e, Error::Diagram(DiagramError::InvalidSyntax(_))));
/// ```
#[derive(Debug, Error, Clone, Serialize, Deserialize)]
pub enum Error {
    #[error("not found: {0}")]
    NotFound(String),

    #[error("invalid input: {0}")]
    InvalidInput(String),

    #[error("storage: {0}")]
    Storage(String),

    #[error("internal: {0}")]
    Internal(String),

    /// Diagram feature error. Converts via `#[from]`.
    #[error("diagram: {0}")]
    Diagram(#[from] DiagramError),
}
