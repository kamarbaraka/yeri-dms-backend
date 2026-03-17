use chrono::{DateTime, Utc};
use sqlx::{Executor, PgPool, Postgres, Row, Transaction};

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

#[derive(Debug, Clone)]
pub struct UserListRow {
    pub app_user_id: i64,
    pub username: String,
    pub roles: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct UserRoleItem {
    pub user_role_id: i64,
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct UserDetails {
    pub app_user_id: i64,
    pub username: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub email: String,
    pub description: Option<String>,
    pub profile_url: Option<String>,
    pub roles: Vec<UserRoleItem>,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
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

pub async fn username_exists(pool: &PgPool, username: &str) -> Result<bool, AuthError> {
    let row = sqlx::query(
        r#"
        SELECT 1 as exists_flag
        FROM dmsapp.app_user
        WHERE username = $1
        LIMIT 1
        "#,
    )
    .bind(username)
    .fetch_optional(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    Ok(row.is_some())
}

pub async fn existing_role_ids(pool: &PgPool, role_ids: &[i64]) -> Result<Vec<i64>, AuthError> {
    if role_ids.is_empty() {
        return Ok(vec![]);
    }

    let rows = sqlx::query(
        r#"
        SELECT user_role_id
        FROM dmsapp.user_role
        WHERE user_role_id = ANY($1)
        "#,
    )
    .bind(role_ids)
    .fetch_all(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        out.push(
            r.try_get::<i64, _>("user_role_id")
                .map_err(|_| AuthError::DatabaseError)?,
        );
    }

    Ok(out)
}

pub async fn insert_user_returning_id<'e, E>(
    executor: E,
    username: &str,
    first_name: Option<&str>,
    last_name: Option<&str>,
    email: &str,
    description: Option<&str>,
    password: &str,
    cmis_person_id: &str,
    cmis_basic_auth_token: &str,
    created_by: i64,
) -> Result<i64, AuthError>
where
    E: Executor<'e, Database = Postgres>,
{
    let row = sqlx::query(
        r#"
        INSERT INTO dmsapp.app_user (
            username,
            first_name,
            last_name,
            email,
            description,
            password,
            cmis_person_id,
            cmis_basic_auth_token,
            is_active,
            created_by,
            updated_by
        ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,TRUE,$9,$10)
        RETURNING app_user_id
        "#,
    )
    .bind(username)
    .bind(first_name)
    .bind(last_name)
    .bind(email)
    .bind(description)
    .bind(password)
    .bind(cmis_person_id)
    .bind(cmis_basic_auth_token)
    .bind(created_by)
    .bind(created_by)
    .fetch_one(executor)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    row.try_get::<i64, _>("app_user_id")
        .map_err(|_| AuthError::DatabaseError)
}

pub async fn insert_users_roles(
    tx: &mut Transaction<'_, Postgres>,
    app_user_id: i64,
    user_role_ids: &[i64],
    created_by: i64,
) -> Result<(), AuthError> {
    for role_id in user_role_ids {
        sqlx::query(
            r#"
            INSERT INTO dmsapp.users_roles (
                app_user_id,
                user_role_id,
                is_active,
                created_by,
                updated_by
            ) VALUES ($1,$2,TRUE,$3,$4)
            "#,
        )
        .bind(app_user_id)
        .bind(role_id)
        .bind(created_by)
        .bind(created_by)
        .execute(&mut **tx)
        .await
        .map_err(|_| AuthError::DatabaseError)?;
    }

    Ok(())
}

pub async fn count_active_users(pool: &PgPool) -> Result<i64, AuthError> {
    let row = sqlx::query(
        r#"SELECT COUNT(*)::BIGINT as total FROM dmsapp.app_user WHERE is_active = TRUE"#,
    )
    .fetch_one(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    Ok(row.try_get::<i64, _>("total").unwrap_or(0))
}

pub async fn list_active_users_paginated(pool: &PgPool, offset: i64, limit: i64) -> Result<Vec<UserListRow>, AuthError> {
    let rows = sqlx::query(
        r#"
        SELECT
            u.app_user_id,
            u.username,
            u.created_at,
            u.updated_at,
            COALESCE(
                ARRAY_AGG(r.name) FILTER (WHERE ur.is_active = TRUE AND r.is_active = TRUE),
                '{}'::text[]
            ) as roles
        FROM dmsapp.app_user u
        LEFT JOIN dmsapp.users_roles ur ON u.app_user_id = ur.app_user_id
        LEFT JOIN dmsapp.user_role r ON r.user_role_id = ur.user_role_id
        WHERE u.is_active = TRUE
        GROUP BY u.app_user_id, u.username, u.created_at, u.updated_at
        ORDER BY u.created_at DESC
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
        let roles: Vec<String> = r.try_get("roles").unwrap_or_default();
        out.push(UserListRow {
            app_user_id: r.try_get("app_user_id").map_err(|_| AuthError::DatabaseError)?,
            username: r.try_get("username").map_err(|_| AuthError::DatabaseError)?,
            roles,
            created_at: r.try_get("created_at").map_err(|_| AuthError::DatabaseError)?,
            updated_at: r.try_get("updated_at").map_err(|_| AuthError::DatabaseError)?,
        });
    }

    Ok(out)
}

pub async fn find_user_details_by_id(pool: &PgPool, app_user_id: i64) -> Result<Option<UserDetails>, AuthError> {
    let row = sqlx::query(
        r#"
        SELECT
            app_user_id,
            username,
            first_name,
            last_name,
            email,
            description,
            profile_url,
            is_active,
            created_at,
            updated_at
        FROM dmsapp.app_user
        WHERE app_user_id = $1
        LIMIT 1
        "#,
    )
    .bind(app_user_id)
    .fetch_optional(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    let Some(r) = row else { return Ok(None); };

    let roles_rows = sqlx::query(
        r#"
        SELECT r.user_role_id, r.name
        FROM dmsapp.users_roles ur
        JOIN dmsapp.user_role r ON r.user_role_id = ur.user_role_id
        WHERE ur.app_user_id = $1
          AND ur.is_active = TRUE
        ORDER BY r.user_role_id ASC
        "#,
    )
    .bind(app_user_id)
    .fetch_all(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    let mut roles = Vec::with_capacity(roles_rows.len());
    for rr in roles_rows {
        roles.push(UserRoleItem {
            user_role_id: rr.try_get("user_role_id").map_err(|_| AuthError::DatabaseError)?,
            name: rr.try_get("name").map_err(|_| AuthError::DatabaseError)?,
        });
    }

    Ok(Some(UserDetails {
        app_user_id: r.try_get("app_user_id").map_err(|_| AuthError::DatabaseError)?,
        username: r.try_get("username").map_err(|_| AuthError::DatabaseError)?,
        first_name: r.try_get("first_name").ok(),
        last_name: r.try_get("last_name").ok(),
        email: r.try_get("email").map_err(|_| AuthError::DatabaseError)?,
        description: r.try_get("description").ok(),
        profile_url: r.try_get("profile_url").ok(),
        roles,
        is_active: r.try_get("is_active").map_err(|_| AuthError::DatabaseError)?,
        created_at: r.try_get("created_at").map_err(|_| AuthError::DatabaseError)?,
        updated_at: r.try_get("updated_at").map_err(|_| AuthError::DatabaseError)?,
    }))
}

pub async fn set_user_active(pool: &PgPool, app_user_id: i64, is_active: bool, updated_by: i64) -> Result<u64, AuthError> {
    let res = sqlx::query(
        r#"
        UPDATE dmsapp.app_user
        SET is_active = $2,
            updated_at = CURRENT_TIMESTAMP,
            updated_by = $3
        WHERE app_user_id = $1
        "#,
    )
    .bind(app_user_id)
    .bind(is_active)
    .bind(updated_by)
    .execute(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    Ok(res.rows_affected())
}
