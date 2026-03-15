use chrono::{DateTime, Utc};
use sqlx::PgPool;

use crate::domain::errors::auth_error::AuthError;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct DbUser {
    pub app_user_id: i64,
    pub username: String,
    pub password: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub email: String,
    pub description: Option<String>,
    pub is_active: bool,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
}

pub async fn find_by_username(pool: &PgPool, username: &str) -> Result<Option<DbUser>, AuthError> {
    sqlx::query_as::<_, DbUser>(
        r#"
        SELECT
            app_user_id,
            username,
            password,
            first_name,
            last_name,
            email,
            description,
            is_active,
            created_at,
            updated_at
        FROM dmsapp.app_user
        WHERE username = $1
        "#,
    )
    .bind(username)
    .fetch_optional(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)
}
