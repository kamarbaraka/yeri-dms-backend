use std::net::IpAddr;

use chrono::{Duration as ChronoDuration, Utc};
use jwt_simple::prelude::*;
use sqlx::PgPool;

use crate::{
    config::app_config::AppConfig,
    domain::{
        entities::user_profile::UserProfile,
        errors::auth_error::AuthError,
    },
    repositories::{
        role_repository,
        session_repository,
        user_repository,
    },
};

#[derive(Debug, Clone)]
pub struct LoginResult {
    pub app_user_id: i64,
    pub token: String,
    pub profile: UserProfile,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct JwtCustomClaims {
    app_user_id: i64,
    user_session_id: i64,
    username: String,
    first_name: Option<String>,
    last_name: Option<String>,
    email: String,
}

pub async fn login(
    config: &AppConfig,
    pool: &PgPool,
    username: &str,
    password: &str,
    user_agent: &str,
    ip_address: Option<IpAddr>,
) -> Result<LoginResult, AuthError> {
    let mut tx = pool.begin().await.map_err(|_| AuthError::DatabaseError)?;

    let user = user_repository::find_by_username(pool, username)
        .await?
        .ok_or(AuthError::InvalidCredentials)?;

    if !user.is_active {
        return Err(AuthError::AccountDisabled);
    }

    if !constant_time_equals(password.as_bytes(), user.password.as_bytes()) {
        return Err(AuthError::InvalidCredentials);
    }

    let roles = role_repository::find_active_role_names_for_user(pool, user.app_user_id).await?;

    let key = HS256Key::from_bytes(config.jwt_secret.as_bytes());
    let expires = Utc::now() + ChronoDuration::milliseconds(config.jwt_expiry_ms as i64);

    let user_session_id = session_repository::create_session_returning_id(
        &mut *tx,
        user.app_user_id,
        user_agent,
        ip_address,
        expires,
    )
    .await?;

    let claims = Claims::with_custom_claims(
        JwtCustomClaims {
            app_user_id: user.app_user_id,
            user_session_id,
            username: user.username.clone(),
            first_name: user.first_name.clone(),
            last_name: user.last_name.clone(),
            email: user.email.clone(),
        },
        Duration::from_millis(config.jwt_expiry_ms),
    );

    let token = key
        .authenticate(claims)
        .map_err(|_| AuthError::SystemError)?;

    session_repository::set_session_token(&mut *tx, user_session_id, &token).await?;
    tx.commit().await.map_err(|_| AuthError::DatabaseError)?;

    Ok(LoginResult {
        app_user_id: user.app_user_id,
        token,
        profile: UserProfile {
            username: user.username,
            first_name: user.first_name,
            last_name: user.last_name,
            email: user.email,
            description: user.description,
            profile_url: "".to_string(),
            is_active: user.is_active,
            created_at: user.created_at,
            updated_at: user.updated_at,
            roles,
        },
    })
}

fn constant_time_equals(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for i in 0..a.len() {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}
