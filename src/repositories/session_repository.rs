use std::net::IpAddr;

use chrono::{DateTime, Utc};
use sqlx::PgPool;

use crate::domain::errors::auth_error::AuthError;

pub async fn create_session(
    pool: &PgPool,
    app_user_id: i64,
    user_agent: &str,
    ip_address: Option<IpAddr>,
    auth_token: &str,
    expires_at: DateTime<Utc>,
) -> Result<(), AuthError> {
    sqlx::query(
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
        "#,
    )
    .bind(app_user_id)
    .bind(user_agent)
    .bind(ip_address.map(|ip| ip.to_string()))
    .bind(auth_token)
    .bind(expires_at)
    .execute(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    Ok(())
}
