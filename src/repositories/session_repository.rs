use std::net::IpAddr;

use chrono::{DateTime, Utc};
use sqlx::{Executor, Postgres, Row};

use crate::domain::errors::auth_error::AuthError;

#[derive(Debug, Clone)]
pub struct SessionState {
    pub app_user_id: i64,
    pub is_revoked: bool,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct ActiveSession {
    pub user_session_id: i64,
    pub app_user_id: i64,
    pub expires_at: DateTime<Utc>,
}

pub async fn create_session_returning_id<'e, E>(
    executor: E,
    app_user_id: i64,
    user_agent: &str,
    ip_address: Option<IpAddr>,
    expires_at: DateTime<Utc>,
) -> Result<i64, AuthError>
where
    E: Executor<'e, Database = Postgres>,
{
    let row = sqlx::query(
        r#"
        INSERT INTO dmsapp.user_session (
            app_user_id,
            user_agent,
            ip_address,
            auth_token,
            expires_at,
            is_revoked,
            created_at,
            updated_at
        ) VALUES ($1, $2, $3::inet, $4, $5, FALSE, now(), now())
        RETURNING user_session_id
        "#,
    )
    .bind(app_user_id)
    .bind(user_agent)
    .bind(ip_address.map(|ip| ip.to_string()))
    .bind("")
    .bind(expires_at)
    .fetch_one(executor)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    row.try_get::<i64, _>("user_session_id")
        .map_err(|_| AuthError::DatabaseError)
}

pub async fn set_session_token<'e, E>(
    executor: E,
    user_session_id: i64,
    auth_token: &str,
) -> Result<(), AuthError>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query(
        r#"
        UPDATE dmsapp.user_session
        SET auth_token = $2,
            updated_at = now()
        WHERE user_session_id = $1
        "#,
    )
    .bind(user_session_id)
    .bind(auth_token)
    .execute(executor)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    Ok(())
}

pub async fn find_session_state_by_id<'e, E>(
    executor: E,
    user_session_id: i64,
) -> Result<Option<SessionState>, AuthError>
where
    E: Executor<'e, Database = Postgres>,
{
    let row = sqlx::query(
        r#"
        SELECT app_user_id, is_revoked, expires_at
        FROM dmsapp.user_session
        WHERE user_session_id = $1
        "#,
    )
    .bind(user_session_id)
    .fetch_optional(executor)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    let Some(row) = row else {
        return Ok(None);
    };

    let app_user_id = row.try_get::<i64, _>("app_user_id").map_err(|_| AuthError::DatabaseError)?;
    let is_revoked = row.try_get::<bool, _>("is_revoked").map_err(|_| AuthError::DatabaseError)?;
    let expires_at = row
        .try_get::<DateTime<Utc>, _>("expires_at")
        .map_err(|_| AuthError::DatabaseError)?;

    Ok(Some(SessionState {
        app_user_id,
        is_revoked,
        expires_at,
    }))
}

pub async fn revoke_session_by_id<'e, E>(
    executor: E,
    user_session_id: i64,
) -> Result<u64, AuthError>
where
    E: Executor<'e, Database = Postgres>,
{
    let res = sqlx::query(
        r#"
        UPDATE dmsapp.user_session
        SET is_revoked = TRUE,
            updated_at = now()
        WHERE user_session_id = $1
        "#,
    )
    .bind(user_session_id)
    .execute(executor)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    Ok(res.rows_affected())
}

pub async fn find_active_session_by_token(
    pool: &sqlx::PgPool,
    auth_token: &str,
) -> Result<Option<ActiveSession>, AuthError> {
    let row = sqlx::query(
        r#"
        SELECT user_session_id, app_user_id, expires_at
        FROM dmsapp.user_session
        WHERE auth_token = $1
          AND is_revoked = FALSE
          AND expires_at > CURRENT_TIMESTAMP
        ORDER BY created_at DESC
        LIMIT 1
        "#,
    )
    .bind(auth_token)
    .fetch_optional(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    let Some(r) = row else {
        return Ok(None);
    };

    Ok(Some(ActiveSession {
        user_session_id: r.try_get("user_session_id").map_err(|_| AuthError::DatabaseError)?,
        app_user_id: r.try_get("app_user_id").map_err(|_| AuthError::DatabaseError)?,
        expires_at: r.try_get("expires_at").map_err(|_| AuthError::DatabaseError)?,
    }))
}
