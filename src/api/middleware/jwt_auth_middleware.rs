use axum::{
    body::Body,
    extract::State,
    http::{header, Request, StatusCode},
    middleware::Next,
    response::IntoResponse,
    response::Response,
    Json,
};
use chrono::{TimeZone, Utc};
use jwt_simple::prelude::*;
use sha2::{Digest, Sha256};

use crate::{
    domain::errors::api_error::ErrorResponse,
    repositories::{app_user_repository, session_repository},
    services::jwt_claims::JwtCustomClaims,
    AppState,
};

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct AuthContext {
    pub authenticated_user_id: i64,
    pub user_session_id: i64,
    pub username: String,
    pub roles: Vec<String>,
    pub auth_token: String,
    pub jwt_id: Option<String>,
}

pub async fn jwt_auth_middleware(
    State(state): State<AppState>,
    mut req: Request<Body>,
    next: Next,
) -> Response {
    let auth = match req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        Some(v) => v,
        None => return to_response(ErrorResponse::auth_header_missing()),
    };

    let token: String = match auth.strip_prefix("Bearer ") {
        Some(v) if !v.trim().is_empty() => v.trim().to_string(),
        _ => return to_response(ErrorResponse::unauthorized()),
    };

    let key = HS256Key::from_bytes(state.config.jwt_secret.as_bytes());

    let claims = match key.verify_token::<JwtCustomClaims>(&token, None) {
        Ok(c) => c,
        Err(e) => {
            let msg = format!("{e}").to_ascii_lowercase();
            if msg.contains("expired") {
                return to_response(ErrorResponse::expired_token());
            }
            return to_response(ErrorResponse::invalid_token());
        }
    };

    let Some(exp) = claims.expires_at else {
        return to_response(ErrorResponse::invalid_token());
    };

    // jwt-simple exposes exp as its own Duration type (seconds since epoch).
    // Convert to chrono for a strict "expired token" response.
    let exp_dt = Utc
        .timestamp_opt(exp.as_secs() as i64, 0)
        .single()
        .unwrap_or_else(Utc::now);

    if exp_dt <= Utc::now() {
        return to_response(ErrorResponse::expired_token());
    }

    let custom = claims.custom;

    if custom.app_user_id <= 0 || custom.user_session_id <= 0 {
        return to_response(ErrorResponse::invalid_token());
    }

    let session = match state.session_cache.get(&token).await {
        Some(s) => {
            if s.expires_at <= Utc::now() {
                state.session_cache.invalidate(&token).await;
                None
            } else {
                Some(s)
            }
        }
        None => {
            let mut hasher = Sha256::new();
            hasher.update(token.as_bytes());
            let token_hash = format!("{:x}", hasher.finalize());

            let s = match session_repository::find_active_session_by_token(&state.db_pool, &token_hash).await {
                Ok(v) => v,
                Err(_) => return to_response(ErrorResponse::system()),
            };

            if let Some(ref sess) = s {
                if sess.expires_at > Utc::now() {
                    state
                        .session_cache
                        .insert(token.clone(), sess.clone())
                        .await;
                }
            }

            s
        }
    };

    let Some(session) = session else {
        return to_response(ErrorResponse::invalid_or_revoked_session());
    };

    if session.app_user_id != custom.app_user_id || session.user_session_id != custom.user_session_id {
        return to_response(ErrorResponse::invalid_or_revoked_session());
    }

    let is_active = match app_user_repository::is_user_active(&state.db_pool, custom.app_user_id).await {
        Ok(v) => v,
        Err(_) => return to_response(ErrorResponse::system()),
    };

    match is_active {
        Some(true) => {}
        Some(false) => return to_response(ErrorResponse::forbidden()),
        None => return to_response(ErrorResponse::unauthorized()),
    }

    req.extensions_mut().insert(AuthContext {
        authenticated_user_id: custom.app_user_id,
        user_session_id: custom.user_session_id,
        username: custom.username,
        roles: custom.roles,
        auth_token: token,
        jwt_id: claims.jwt_id,
    });

    next.run(req).await
}

pub async fn jwt_auth_middleware_allow_login(
    State(state): State<AppState>,
    req: Request<Body>,
    next: Next,
) -> Response {
    if req.uri().path().ends_with("/login") {
        return next.run(req).await;
    }

    jwt_auth_middleware(State(state), req, next).await
}

fn to_response((status, body): (StatusCode, Json<ErrorResponse>)) -> Response {
    (status, body).into_response()
}
