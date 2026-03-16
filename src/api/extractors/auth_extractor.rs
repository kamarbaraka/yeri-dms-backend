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
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let auth = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(ErrorResponse::auth_header_missing)?;

        let token = match auth.strip_prefix("Bearer ") {
            Some(v) if !v.trim().is_empty() => v.trim(),
            _ => return Err(ErrorResponse::auth_header_missing()),
        };

        let key = HS256Key::from_bytes(state.config.jwt_secret.as_bytes());

        let claims = key
            .verify_token::<JwtCustomClaims>(token, None)
            .map_err(|_| ErrorResponse::invalid_token())?;

        let Some(_exp) = claims.expires_at else {
            return Err(ErrorResponse::invalid_token());
        };
        let Some(_iat) = claims.issued_at else {
            return Err(ErrorResponse::invalid_token());
        };

        let custom = claims.custom;

        if custom.user_session_id <= 0 {
            return Err(ErrorResponse::invalid_token());
        }

        if custom.roles.is_empty() {
            return Err(ErrorResponse::invalid_token());
        }

        Ok(Self {
            app_user_id: custom.app_user_id,
            username: custom.username,
            roles: custom.roles,
            user_session_id: custom.user_session_id,
        })
    }
}
