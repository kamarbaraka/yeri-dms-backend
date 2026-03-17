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
pub struct SecuredUser {
    pub app_user_id: i64,
    pub username: String,
    pub roles: Vec<String>,
}

impl SecuredUser {
    pub fn is_admin(&self) -> bool {
        self.roles
            .iter()
            .any(|r| r.eq_ignore_ascii_case("admin"))
    }
}

impl FromRequestParts<AppState> for SecuredUser {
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

        if ctx.roles.is_empty() {
            return Err(ErrorResponse::unauthorized());
        }

        Ok(Self {
            app_user_id: ctx.authenticated_user_id,
            username: ctx.username,
            roles: ctx.roles,
        })
    }
}
