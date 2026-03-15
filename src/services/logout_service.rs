use chrono::Utc;
use sqlx::PgPool;

use crate::{
    config::app_config::AppConfig,
    domain::errors::auth_error::AuthError,
    repositories::session_repository,
};

#[derive(Debug, thiserror::Error)]
pub enum LogoutError {
    #[error("invalid_token")]
    InvalidToken,

    #[error("session_not_found")]
    SessionNotFound,

    #[error("system_error")]
    SystemError,
}

pub async fn logout(
    _config: &AppConfig,
    pool: &PgPool,
    app_user_id: i64,
    user_session_id: i64,
) -> Result<(), LogoutError> {
    let mut tx = pool.begin().await.map_err(|_| LogoutError::SystemError)?;

    let session = session_repository::find_session_state_by_id(&mut *tx, user_session_id)
        .await
        .map_err(map_repo_error)?
        .ok_or(LogoutError::SessionNotFound)?;

    if session.app_user_id != app_user_id {
        return Err(LogoutError::InvalidToken);
    }

    if session.is_revoked {
        return Err(LogoutError::SessionNotFound);
    }

    if session.expires_at <= Utc::now() {
        return Err(LogoutError::SessionNotFound);
    }

    let rows = session_repository::revoke_session_by_id(&mut *tx, user_session_id)
        .await
        .map_err(map_repo_error)?;

    if rows != 1 {
        return Err(LogoutError::SessionNotFound);
    }

    tx.commit().await.map_err(|_| LogoutError::SystemError)?;
    Ok(())
}

fn map_repo_error(e: AuthError) -> LogoutError {
    match e {
        AuthError::DatabaseError => LogoutError::SystemError,
        _ => LogoutError::SystemError,
    }
}
