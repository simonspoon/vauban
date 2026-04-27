//! Error variants. Exhaustive. Every failure path maps to one.
//!
//! Feature-specific error types (e.g. [`crate::canvas::CanvasError`]) wrap
//! into this top-level enum via `#[from]` so core handlers can use `?`.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::canvas::CanvasError;

/// Top-level Error returned by `core::execute`.
///
/// ```
/// use vauban_contract::{Error, canvas::CanvasError};
/// let e: Error = CanvasError::NotFound("doc.canvas.json".into()).into();
/// assert!(matches!(e, Error::Canvas(CanvasError::NotFound(_))));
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

    /// Canvas feature error. Converts via `#[from]`.
    #[error("canvas: {0}")]
    Canvas(#[from] CanvasError),
}
