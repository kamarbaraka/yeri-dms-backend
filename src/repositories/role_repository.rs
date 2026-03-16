use chrono::{DateTime, Utc};
use sqlx::{PgPool, Row};

use crate::domain::errors::auth_error::AuthError;

#[derive(Debug, Clone)]
pub struct UserRoleListRow {
    pub user_role_id: i64,
    pub name: String,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct UserRoleDetails {
    pub user_role_id: i64,
    pub name: String,
    pub description: Option<String>,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct UserRoleState {
    pub user_role_id: i64,
    pub is_active: bool,
}

pub async fn is_admin_user(pool: &PgPool, authenticated_user_id: i64) -> Result<bool, AuthError> {
    let row = sqlx::query(
        r#"
        SELECT 1 as exists_flag
        FROM dmsapp.users_roles ur
        JOIN dmsapp.user_role r ON r.user_role_id = ur.user_role_id
        WHERE ur.app_user_id = $1
          AND ur.is_active = TRUE
          AND r.name = 'admin'
          AND r.is_active = TRUE
        LIMIT 1
        "#,
    )
    .bind(authenticated_user_id)
    .fetch_optional(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    Ok(row.is_some())
}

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

pub async fn count_roles(pool: &PgPool) -> Result<i64, AuthError> {
    let row = sqlx::query(
        r#"
        SELECT COUNT(*)::BIGINT as total
        FROM dmsapp.user_role
        "#,
    )
    .fetch_one(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    Ok(row.try_get::<i64, _>("total").unwrap_or(0))
}

pub async fn list_roles_paginated(pool: &PgPool, offset: i64, limit: i64) -> Result<Vec<UserRoleListRow>, AuthError> {
    let rows = sqlx::query(
        r#"
        SELECT
            user_role_id,
            name,
            is_active,
            created_at,
            updated_at
        FROM dmsapp.user_role
        ORDER BY created_at DESC
        OFFSET $1 LIMIT $2
        "#,
    )
    .bind(offset)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        out.push(UserRoleListRow {
            user_role_id: r.try_get("user_role_id").map_err(|_| AuthError::DatabaseError)?,
            name: r.try_get("name").map_err(|_| AuthError::DatabaseError)?,
            is_active: r.try_get("is_active").map_err(|_| AuthError::DatabaseError)?,
            created_at: r.try_get("created_at").map_err(|_| AuthError::DatabaseError)?,
            updated_at: r.try_get("updated_at").map_err(|_| AuthError::DatabaseError)?,
        });
    }

    Ok(out)
}

pub async fn find_role_by_id(pool: &PgPool, user_role_id: i64) -> Result<Option<UserRoleDetails>, AuthError> {
    let row = sqlx::query(
        r#"
        SELECT
            user_role_id,
            name,
            description,
            is_active,
            created_at,
            updated_at
        FROM dmsapp.user_role
        WHERE user_role_id = $1
        LIMIT 1
        "#,
    )
    .bind(user_role_id)
    .fetch_optional(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    let Some(r) = row else { return Ok(None); };

    Ok(Some(UserRoleDetails {
        user_role_id: r.try_get("user_role_id").map_err(|_| AuthError::DatabaseError)?,
        name: r.try_get("name").map_err(|_| AuthError::DatabaseError)?,
        description: r.try_get("description").ok(),
        is_active: r.try_get("is_active").map_err(|_| AuthError::DatabaseError)?,
        created_at: r.try_get("created_at").map_err(|_| AuthError::DatabaseError)?,
        updated_at: r.try_get("updated_at").map_err(|_| AuthError::DatabaseError)?,
    }))
}

pub async fn find_role_state_by_id(pool: &PgPool, user_role_id: i64) -> Result<Option<UserRoleState>, AuthError> {
    let row = sqlx::query(
        r#"SELECT user_role_id, is_active FROM dmsapp.user_role WHERE user_role_id = $1 LIMIT 1"#,
    )
    .bind(user_role_id)
    .fetch_optional(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    let Some(r) = row else { return Ok(None); };

    Ok(Some(UserRoleState {
        user_role_id: r.try_get("user_role_id").map_err(|_| AuthError::DatabaseError)?,
        is_active: r.try_get("is_active").map_err(|_| AuthError::DatabaseError)?,
    }))
}

pub async fn set_role_active(pool: &PgPool, user_role_id: i64, active: bool) -> Result<u64, AuthError> {
    let res = sqlx::query(
        r#"
        UPDATE dmsapp.user_role
        SET is_active = $2,
            updated_at = CURRENT_TIMESTAMP
        WHERE user_role_id = $1
        "#,
    )
    .bind(user_role_id)
    .bind(active)
    .execute(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    Ok(res.rows_affected())
}
