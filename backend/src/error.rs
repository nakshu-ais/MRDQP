use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("invalid credentials")]
    InvalidCredentials,

    #[error("account locked until {0}")]
    AccountLocked(String),

    #[error("account inactive")]
    AccountInactive,

    #[error("unauthorized")]
    Unauthorized,

    #[error("forbidden")]
    Forbidden,

    #[error("not found")]
    NotFound,

    #[error("bad request: {0}")]
    BadRequest(String),

    #[error("conflict: {0}")]
    Conflict(String),

    #[error("internal error")]
    Internal(#[from] anyhow::Error),

    #[error("database error")]
    Sqlx(#[from] sqlx::Error),

    #[error("jwt error")]
    Jwt(#[from] jsonwebtoken::errors::Error),

    #[error("password hash error: {0}")]
    Password(String),
}

impl From<argon2::password_hash::Error> for AppError {
    fn from(e: argon2::password_hash::Error) -> Self {
        AppError::Password(e.to_string())
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, code, message) = match &self {
            AppError::InvalidCredentials => {
                (StatusCode::UNAUTHORIZED, "invalid_credentials", self.to_string())
            }
            AppError::AccountLocked(_) => {
                (StatusCode::LOCKED, "account_locked", self.to_string())
            }
            AppError::AccountInactive => {
                (StatusCode::FORBIDDEN, "account_inactive", self.to_string())
            }
            AppError::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized", self.to_string()),
            AppError::Forbidden => (StatusCode::FORBIDDEN, "forbidden", self.to_string()),
            AppError::NotFound => (StatusCode::NOT_FOUND, "not_found", self.to_string()),
            AppError::BadRequest(_) => {
                (StatusCode::BAD_REQUEST, "bad_request", self.to_string())
            }
            AppError::Conflict(_) => (StatusCode::CONFLICT, "conflict", self.to_string()),
            // Internal tool: surface the real failure text so users can self-diagnose
            // (e.g. "duplicate key value violates unique constraint ...", transform
            // errors, join/permission problems) instead of an opaque "internal error".
            AppError::Internal(e) => {
                tracing::error!(error = ?e, "internal error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal_error",
                    format!("{e:#}"), // anyhow alternate: includes the cause chain
                )
            }
            AppError::Sqlx(e) => {
                tracing::error!(error = ?e, "database error");
                let msg = match e {
                    sqlx::Error::Database(db) => {
                        let m = db.message().to_string();
                        if m.contains("unique constraint") || m.contains("duplicate key") {
                            format!("conflict: {m} — a row with these unique values already exists")
                        } else if m.contains("foreign key") {
                            format!("invalid reference: {m} — the referenced record does not exist")
                        } else {
                            format!("database error: {m}")
                        }
                    }
                    sqlx::Error::RowNotFound => "not found: the requested record does not exist".to_string(),
                    other => format!("database error: {other}"),
                };
                (StatusCode::INTERNAL_SERVER_ERROR, "database_error", msg)
            }
            AppError::Jwt(e) => {
                tracing::warn!(error = ?e, "jwt error");
                (StatusCode::UNAUTHORIZED, "invalid_token", "invalid token".to_string())
            }
            AppError::Password(msg) => {
                tracing::error!(error = %msg, "password hash error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "password_error",
                    "password error".to_string(),
                )
            }
        };

        (status, Json(json!({ "error": { "code": code, "message": message } }))).into_response()
    }
}

pub type AppResult<T> = std::result::Result<T, AppError>;
