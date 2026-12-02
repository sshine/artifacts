//! The two failure kinds the binary distinguishes.
//!
//! A request-scoped `Error` is something a client did or a dependency hiccuped on,
//! and becomes an HTTP response. A `StartupError` is a reason not to start at all,
//! and is reported by the operator path (`main`) rather than to whoever asked.

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use wat_common::ApiError;

/// A reason not to start. Reported on stderr with its whole cause chain.
#[derive(Debug, thiserror::Error)]
pub enum StartupError {
    #[error("the {what} is not a URL: {source}")]
    BadUrl {
        what: &'static str,
        source: url::ParseError,
    },

    #[error("the data directory could not be created: {source}")]
    DataDir { source: std::io::Error },

    #[error("an address could not be bound: {source}")]
    Bind { source: std::io::Error },

    #[error("the server stopped on its own: {source}")]
    Serve { source: std::io::Error },

    #[error("the database could not be opened or migrated: {source}")]
    Database { source: sqlx::Error },

    #[error("the identity provider could not be reached: {source}")]
    Oidc { source: crate::auth::AuthError },
}

/// A request-scoped failure, mapped onto a status and an `ApiError` body.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    BadRequest(String),

    #[error("unauthorized: {0}")]
    Unauthorized(String),

    #[error("not found")]
    NotFound,

    #[error("{0}")]
    Conflict(String),

    #[error("storage: {source}")]
    Storage {
        source: std::io::Error,
    },

    #[error("database: {source}")]
    Database {
        source: sqlx::Error,
    },
}

impl From<std::io::Error> for Error {
    fn from(source: std::io::Error) -> Self {
        Self::Storage { source }
    }
}

impl From<sqlx::Error> for Error {
    fn from(source: sqlx::Error) -> Self {
        // A push under someone else's name trips the unique index before anything
        // else in this crate can say it more kindly.
        if let sqlx::Error::Database(db) = &source {
            if db.is_unique_violation() {
                return Self::Conflict(
                    "that artifact name is taken under this owner name".to_owned(),
                );
            }
        }
        Self::Database { source }
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let status = match &self {
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::Unauthorized(_) => StatusCode::UNAUTHORIZED,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Conflict(_) => StatusCode::CONFLICT,
            Self::Storage { .. } | Self::Database { .. } => {
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };

        if let Self::Storage { .. } | Self::Database { .. } = &self {
            tracing::error!("{self:#}");
        }

        // The message rather than the variant name: the CLI prints it as-is, and
        // "name is taken" said by the server beats "Conflict" said by nobody.
        let body = self.to_string();
        (status, Json(ApiError::new(body))).into_response()
    }
}
