//! Error types shared by the modules and their mapping to HTTP responses.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;
use thiserror::Error;

/// Failure reading or writing the read model.
#[derive(Debug, Error)]
pub enum RepoError {
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
    /// A stored value breaks an invariant (e.g. an amount that is not an i128).
    #[error("corrupt data: {0}")]
    Corrupt(String),
}

/// Error returned by the HTTP API. Serialized as
/// `{ "error": "<code>", "message": "<text>" }`.
#[derive(Debug, Error)]
pub enum ApiError {
    #[error("creator not found")]
    CreatorNotFound,
    #[error("invalid address: {0}")]
    InvalidAddress(String),
    #[error("invalid cursor: {0}")]
    InvalidCursor(String),
    #[error("invalid query: {0}")]
    InvalidQuery(String),
    #[error(transparent)]
    Repo(#[from] RepoError),
}

impl ApiError {
    fn status(&self) -> StatusCode {
        match self {
            Self::CreatorNotFound => StatusCode::NOT_FOUND,
            Self::InvalidAddress(_) | Self::InvalidCursor(_) | Self::InvalidQuery(_) => StatusCode::BAD_REQUEST,
            Self::Repo(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    /// Stable machine-readable code for the frontend.
    fn code(&self) -> &'static str {
        match self {
            Self::CreatorNotFound => "creator_not_found",
            Self::InvalidAddress(_) => "invalid_address",
            Self::InvalidCursor(_) => "invalid_cursor",
            Self::InvalidQuery(_) => "invalid_query",
            Self::Repo(_) => "internal",
        }
    }
}

#[derive(Serialize)]
struct ErrorBody {
    error: &'static str,
    message: String,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let message = match &self {
            Self::Repo(err) => {
                // Details stay in the logs, not in the response.
                tracing::error!(error = %err, "request failed");
                "internal error".to_string()
            }
            other => other.to_string(),
        };
        let body = ErrorBody {
            error: self.code(),
            message,
        };
        (self.status(), Json(body)).into_response()
    }
}
