use axum::{http::StatusCode, response::{IntoResponse, Response}, Json};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct ErrorResponse {
    pub status: &'static str,
    pub code: String,
    pub message: String,
}

impl ErrorResponse {
    pub fn validation(message: impl Into<String>) -> (StatusCode, Json<Self>) {
        (
            StatusCode::BAD_REQUEST,
            Json(Self {
                status: "error",
                code: "VALIDATION_ERROR".to_string(),
                message: message.into(),
            }),
        )
    }

    pub fn invalid_credentials() -> (StatusCode, Json<Self>) {
        (
            StatusCode::UNAUTHORIZED,
            Json(Self {
                status: "error",
                code: "INVALID_CREDENTIALS".to_string(),
                message: "Invalid username or password".to_string(),
            }),
        )
    }

    pub fn account_disabled() -> (StatusCode, Json<Self>) {
        (
            StatusCode::FORBIDDEN,
            Json(Self {
                status: "error",
                code: "ACCOUNT_DISABLED".to_string(),
                message: "User account is inactive".to_string(),
            }),
        )
    }

    pub fn system() -> (StatusCode, Json<Self>) {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(Self {
                status: "error",
                code: "SYSTEM_ERROR".to_string(),
                message: "Internal server error".to_string(),
            }),
        )
    }

    pub fn auth_header_missing() -> (StatusCode, Json<Self>) {
        (
            StatusCode::UNAUTHORIZED,
            Json(Self {
                status: "error",
                code: "AUTH_HEADER_MISSING".to_string(),
                message: "Authorization header is required".to_string(),
            }),
        )
    }

    pub fn invalid_token() -> (StatusCode, Json<Self>) {
        (
            StatusCode::UNAUTHORIZED,
            Json(Self {
                status: "error",
                code: "INVALID_TOKEN".to_string(),
                message: "Authentication token is invalid or expired".to_string(),
            }),
        )
    }

    pub fn expired_token() -> (StatusCode, Json<Self>) {
        (
            StatusCode::UNAUTHORIZED,
            Json(Self {
                status: "error",
                code: "EXPIREDTOKEN".to_string(),
                message: "Token expired".to_string(),
            }),
        )
    }

    pub fn invalid_or_revoked_session() -> (StatusCode, Json<Self>) {
        (
            StatusCode::UNAUTHORIZED,
            Json(Self {
                status: "error",
                code: "UNAUTHORIZED".to_string(),
                message: "Invalid or revoked session".to_string(),
            }),
        )
    }

    pub fn session_not_found() -> (StatusCode, Json<Self>) {
        (
            StatusCode::UNAUTHORIZED,
            Json(Self {
                status: "error",
                code: "SESSION_NOT_FOUND".to_string(),
                message: "Session does not exist or has already expired".to_string(),
            }),
        )
    }

    pub fn unauthorized() -> (StatusCode, Json<Self>) {
        (
            StatusCode::UNAUTHORIZED,
            Json(Self {
                status: "error",
                code: "UNAUTHORIZED".to_string(),
                message: "Authentication required".to_string(),
            }),
        )
    }

    pub fn forbidden() -> (StatusCode, Json<Self>) {
        (
            StatusCode::FORBIDDEN,
            Json(Self {
                status: "error",
                code: "FORBIDDEN".to_string(),
                message: "You do not have permission to access this resource".to_string(),
            }),
        )
    }

    pub fn not_found(message: impl Into<String>) -> (StatusCode, Json<Self>) {
        (
            StatusCode::NOT_FOUND,
            Json(Self {
                status: "error",
                code: "NOT_FOUND".to_string(),
                message: message.into(),
            }),
        )
    }

    pub fn file_group_exists() -> (StatusCode, Json<Self>) {
        (
            StatusCode::CONFLICT,
            Json(Self {
                status: "error",
                code: "FILE_GROUP_EXISTS".to_string(),
                message: "File group name already exists".to_string(),
            }),
        )
    }

    pub fn category_exists() -> (StatusCode, Json<Self>) {
        (
            StatusCode::CONFLICT,
            Json(Self {
                status: "error",
                code: "CATEGORY_EXISTS".to_string(),
                message: "File category name already exists".to_string(),
            }),
        )
    }

    pub fn file_exists() -> (StatusCode, Json<Self>) {
        (
            StatusCode::CONFLICT,
            Json(Self {
                status: "error",
                code: "FILE_EXISTS".to_string(),
                message: "A file with this name already exists in the group".to_string(),
            }),
        )
    }
}

impl IntoResponse for ErrorResponse {
    fn into_response(self) -> Response {
        (StatusCode::INTERNAL_SERVER_ERROR, Json(self)).into_response()
    }
}
