use sqlx::{PgPool, Row};

use crate::domain::errors::auth_error::AuthError;

pub async fn get_cmis_basic_auth_token(pool: &PgPool, app_user_id: i64) -> Result<Option<String>, AuthError> {
    let row = sqlx::query(
        r#"
        SELECT cmis_basic_auth_token
        FROM dmsapp.app_user
        WHERE app_user_id = $1
        "#,
    )
    .bind(app_user_id)
    .fetch_optional(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    Ok(row.and_then(|r| r.try_get::<String, _>("cmis_basic_auth_token").ok()))
}

pub async fn is_user_active(pool: &PgPool, app_user_id: i64) -> Result<Option<bool>, AuthError> {
    let row = sqlx::query(
        r#"
        SELECT is_active
        FROM dmsapp.app_user
        WHERE app_user_id = $1
        LIMIT 1
        "#,
    )
    .bind(app_user_id)
    .fetch_optional(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    Ok(row.and_then(|r| r.try_get::<bool, _>("is_active").ok()))
}
