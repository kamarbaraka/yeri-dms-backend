use axum::{
    extract::FromRequestParts,
    http::{request::Parts, StatusCode},
};
use jwt_simple::prelude::*;

use crate::{
    domain::errors::api_error::ErrorResponse,
    services::jwt_claims::JwtCustomClaims,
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
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let auth = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(ErrorResponse::unauthorized)?;

        let token = match auth.strip_prefix("Bearer ") {
            Some(v) if !v.trim().is_empty() => v.trim(),
            _ => return Err(ErrorResponse::unauthorized()),
        };

        let key = HS256Key::from_bytes(state.config.jwt_secret.as_bytes());
        let claims = key
            .verify_token::<JwtCustomClaims>(token, None)
            .map_err(|_| ErrorResponse::unauthorized())?;

        let Some(_exp) = claims.expires_at else {
            return Err(ErrorResponse::unauthorized());
        };
        let Some(_iat) = claims.issued_at else {
            return Err(ErrorResponse::unauthorized());
        };

        let custom = claims.custom;
        if custom.roles.is_empty() {
            return Err(ErrorResponse::unauthorized());
        }

        Ok(Self {
            app_user_id: custom.app_user_id,
            username: custom.username,
            roles: custom.roles,
        })
    }
}
