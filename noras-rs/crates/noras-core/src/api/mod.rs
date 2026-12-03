//! HTTP API (FastAPI's routes, same paths, status codes and error envelope).
pub mod devices;
pub mod downlink;
pub mod routes;
pub mod skills_admin;
pub mod validate;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::{json, Value};

#[derive(Debug)]
pub enum ApiError {
    Http { code: u16, message: String, bearer: bool },
    Validation(validate::Errors),
    Db(sqlx::Error),
}

impl ApiError {
    pub fn http(code: u16, message: &str) -> Self {
        ApiError::Http { code, message: message.to_string(), bearer: false }
    }
    pub fn unauthorized(message: &str) -> Self {
        ApiError::Http { code: 401, message: message.to_string(), bearer: true }
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(e: sqlx::Error) -> Self {
        ApiError::Db(e)
    }
}

pub fn json_response(code: u16, body: Value) -> Response {
    (StatusCode::from_u16(code).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR), axum::Json(body)).into_response()
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        match self {
            ApiError::Http { code, message, bearer } => {
                let kind = match code {
                    404 => "not_found",
                    405 => "method_not_allowed",
                    409 => "conflict",
                    _ => "http_error",
                };
                let mut r = json_response(code, json!({"error": {"code": kind, "message": message, "details": null}}));
                if bearer {
                    r.headers_mut().insert("WWW-Authenticate", "Bearer".parse().unwrap());
                }
                r
            }
            ApiError::Validation(e) => json_response(422, e.body()),
            ApiError::Db(e) => {
                tracing::error!("Database operation failed: {e}");
                json_response(503, json!({"error": {"code": "database_unavailable", "message": "Database is unavailable.", "details": null}}))
            }
        }
    }
}
