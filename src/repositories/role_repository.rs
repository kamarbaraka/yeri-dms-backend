use sqlx::PgPool;
use sqlx::Row;

use crate::domain::errors::auth_error::AuthError;

pub async fn find_active_role_names_for_user(pool: &PgPool, app_user_id: i64) -> Result<Vec<String>, AuthError> {
    let rows = sqlx::query(
        r#"
        SELECT ur.name
        FROM dmsapp.users_roles uar
        JOIN dmsapp.user_role ur
            ON uar.user_role_id = ur.user_role_id
        WHERE uar.app_user_id = $1
          AND uar.is_active = TRUE
          AND ur.is_active = TRUE
        "#,
    )
    .bind(app_user_id)
    .fetch_all(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let name: Option<String> = r.try_get("name").ok();
        if let Some(n) = name {
            out.push(n);
        }
    }

    Ok(out)
}
