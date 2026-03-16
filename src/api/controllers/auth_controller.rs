use std::net::{IpAddr, SocketAddr};

use axum::{
    extract::{ConnectInfo, FromRequest, Request, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use axum_valid::Valid;
use serde::{Deserialize, Serialize};
use serde::de::DeserializeOwned;
use validator::Validate;

use crate::{
    api::extractors::auth_extractor::AuthenticatedClaims,
    domain::errors::{api_error::ErrorResponse, auth_error::AuthError},
    services::auth_service,
    services::logout_service,
    AppState,
};

#[derive(Debug, Deserialize, Validate)]
pub struct LoginRequest {
    #[serde(deserialize_with = "deserialize_trim")]
    #[validate(length(min = 1, max = 60))]
    pub username: String,

    #[serde(deserialize_with = "deserialize_trim")]
    #[validate(length(min = 1, max = 254))]
    pub password: String,
}

#[derive(Debug, Serialize)]
pub struct LogoutResponse {
    pub status: &'static str,
    pub message: &'static str,
}

pub async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
    claims: AuthenticatedClaims,
) -> impl IntoResponse {
    let correlation_id = headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.trim().is_empty())
        .map(|v| v.to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    tracing::info!(
        event = "logout_attempt",
        correlation_id = %correlation_id,
        app_user_id = claims.app_user_id,
        username = %claims.username,
        is_admin = claims.roles.iter().any(|r| r.eq_ignore_ascii_case("admin")),
        "Logout attempt"
    );

    let res = logout_service::logout(
        &state.config,
        &state.db_pool,
        claims.app_user_id,
        claims.user_session_id,
    )
    .await;

    match res {
        Ok(()) => {
            tracing::info!(
                event = "logout_success",
                correlation_id = %correlation_id,
                app_user_id = claims.app_user_id,
                "Logout success"
            );

            (
                StatusCode::OK,
                Json(LogoutResponse {
                    status: "success",
                    message: "Logout successful",
                }),
            )
                .into_response()
        }
        Err(e) => {
            let (status, body) = match e {
                logout_service::LogoutError::InvalidToken => ErrorResponse::invalid_token(),
                logout_service::LogoutError::SessionNotFound => ErrorResponse::session_not_found(),
                logout_service::LogoutError::SystemError => ErrorResponse::system(),
            };

            tracing::warn!(
                event = "logout_failure",
                correlation_id = %correlation_id,
                app_user_id = claims.app_user_id,
                status = status.as_u16(),
                "Logout failure"
            );

            (status, body).into_response()
        }
    }
}

#[derive(Debug, Serialize)]
pub struct LoginResponse {
    pub token: String,
    pub profile: crate::domain::entities::user_profile::UserProfile,
}

pub async fn login(
    State(state): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    payload: ValidatedJson<LoginRequest>,
) -> impl IntoResponse {
    let payload = payload.0;
    let username = payload.username;
    let user_agent = headers
        .get(axum::http::header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();

    let ip_address: Option<IpAddr> = Some(addr.ip());

    tracing::info!(event = "login_attempt", username = %username, "Login attempt");

    let result = auth_service::login(
        &state.config,
        &state.db_pool,
        &username,
        &payload.password,
        &user_agent,
        ip_address,
    )
    .await;

    match result {
        Ok(r) => {
            tracing::info!(event = "login_success", username = %username, user_id = r.app_user_id, "Login success");
            (
                StatusCode::OK,
                Json(LoginResponse {
                    token: r.token,
                    profile: r.profile,
                }),
            )
                .into_response()
        }
        Err(e) => {
            let (status, body) = map_auth_error(e);
            tracing::warn!(event = "login_failure", username = %username, status = status.as_u16(), "Login failure");
            (status, body).into_response()
        }
    }
}

fn map_auth_error(err: AuthError) -> (StatusCode, Json<ErrorResponse>) {
    match err {
        AuthError::InvalidCredentials => ErrorResponse::invalid_credentials(),
        AuthError::AccountDisabled => ErrorResponse::account_disabled(),
        AuthError::DatabaseError | AuthError::SystemError => ErrorResponse::system(),
    }
}

fn deserialize_trim<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let s = String::deserialize(deserializer)?;
    Ok(s.trim().to_string())
}

pub struct ValidatedJson<T>(pub T);

impl<S, T> FromRequest<S> for ValidatedJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Validate,
{
    type Rejection = (StatusCode, Json<ErrorResponse>);

    fn from_request(
        req: Request,
        state: &S,
    ) -> impl std::future::Future<Output = Result<Self, Self::Rejection>> + Send {
        async move {
            let Valid(Json(value)) = Valid::<Json<T>>::from_request(req, state)
                .await
                .map_err(|_| ErrorResponse::validation("Username and password are required"))?;

            Ok(Self(value))
        }
    }
}
