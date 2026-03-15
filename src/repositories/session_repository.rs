use std::net::IpAddr;

use chrono::{DateTime, Utc};
use sqlx::{Executor, Postgres, Row};

use crate::domain::errors::auth_error::AuthError;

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
