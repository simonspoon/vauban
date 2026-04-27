//! Contract Error → HTTP status mapping.
//!
//! Transport only. One variant → one status code. The body is the
//! contract-serialized Error so clients parse it via contract types.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use vauban_contract::canvas::CanvasError;
use vauban_contract::Error;

/// Wrap a contract [`Error`] for use as an axum response.
pub struct ApiError(pub Error);

impl From<Error> for ApiError {
    fn from(e: Error) -> Self {
        ApiError(e)
    }
}

/// Map contract errors to HTTP status codes.
///
/// Kept next to the wrapper so drift is visible in one place. Variant
/// coverage: every [`Error`] variant + every [`CanvasError`] variant.
pub fn status_for(err: &Error) -> StatusCode {
    match err {
        Error::NotFound(_) => StatusCode::NOT_FOUND,
        Error::InvalidInput(_) => StatusCode::BAD_REQUEST,
        Error::Storage(_) => StatusCode::INTERNAL_SERVER_ERROR,
        Error::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        Error::Canvas(c) => match c {
            CanvasError::NotFound(_) => StatusCode::NOT_FOUND,
            CanvasError::TargetNotFound(_) => StatusCode::NOT_FOUND,
            CanvasError::SchemaMismatch { .. } => StatusCode::CONFLICT,
            CanvasError::ValidationFailed(_) => StatusCode::BAD_REQUEST,
            CanvasError::Io(_) => StatusCode::INTERNAL_SERVER_ERROR,
        },
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = status_for(&self.0);
        (status, Json(self.0)).into_response()
    }
}
