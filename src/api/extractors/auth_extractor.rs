use axum::{
    extract::FromRequestParts,
    http::{request::Parts, StatusCode},
};

use crate::{
    api::middleware::jwt_auth_middleware::AuthContext,
    domain::errors::api_error::ErrorResponse,
    AppState,
};

#[derive(Debug, Clone)]
pub struct AuthenticatedClaims {
    pub app_user_id: i64,
    pub username: String,
    pub roles: Vec<String>,
    pub user_session_id: i64,
}

impl FromRequestParts<AppState> for AuthenticatedClaims {
    type Rejection = (StatusCode, axum::Json<ErrorResponse>);

    async fn from_request_parts(
        parts: &mut Parts,
        _state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let ctx = parts
            .extensions
            .get::<AuthContext>()
            .cloned()
            .ok_or_else(ErrorResponse::unauthorized)?;

        if ctx.user_session_id <= 0 {
            return Err(ErrorResponse::invalid_token());
        }

        if ctx.roles.is_empty() {
            return Err(ErrorResponse::invalid_token());
        }

        Ok(Self {
            app_user_id: ctx.authenticated_user_id,
            username: ctx.username,
            roles: ctx.roles,
            user_session_id: ctx.user_session_id,
        })
    }
}
