use chrono::{DateTime, Utc};
use sqlx::{PgPool, Row};

use crate::domain::errors::auth_error::AuthError;

#[derive(Debug, Clone)]
pub struct FileCategoryListRow {
    pub file_category_id: i64,
    pub name: String,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct FileCategoryDetails {
    pub file_category_id: i64,
    pub app_user_id: i64,
    pub name: String,
    pub description: Option<String>,
    pub owner: String,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct FileCategoryState {
    pub app_user_id: i64,
    pub is_active: bool,
}

pub async fn insert(
    pool: &PgPool,
    app_user_id: i64,
    name: &str,
    description: Option<&str>,
) -> Result<Option<i64>, AuthError> {
    let row = sqlx::query(
        r#"
        INSERT INTO dmsapp.file_category (
            app_user_id,
            name,
            description,
            created_by,
            updated_by
        ) VALUES ($1, $2, $3, $4, $5)
        ON CONFLICT (name) DO NOTHING
        RETURNING file_category_id
        "#,
    )
    .bind(app_user_id)
    .bind(name)
    .bind(description)
    .bind(app_user_id)
    .bind(app_user_id)
    .fetch_optional(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    let Some(row) = row else {
        return Ok(None);
    };

    row.try_get::<i64, _>("file_category_id")
        .map(Some)
        .map_err(|_| AuthError::DatabaseError)
}

pub async fn count_all(pool: &PgPool) -> Result<i64, AuthError> {
    let row = sqlx::query(r#"SELECT COUNT(*)::bigint as total FROM dmsapp.file_category"#)
        .fetch_one(pool)
        .await
        .map_err(|_| AuthError::DatabaseError)?;

    row.try_get::<i64, _>("total")
        .map_err(|_| AuthError::DatabaseError)
}

pub async fn count_by_owner(pool: &PgPool, app_user_id: i64) -> Result<i64, AuthError> {
    let row = sqlx::query(
        r#"SELECT COUNT(*)::bigint as total FROM dmsapp.file_category WHERE app_user_id = $1"#,
    )
    .bind(app_user_id)
    .fetch_one(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    row.try_get::<i64, _>("total")
        .map_err(|_| AuthError::DatabaseError)
}

pub async fn list_all_paginated(
    pool: &PgPool,
    offset: i64,
    limit: i64,
) -> Result<Vec<FileCategoryListRow>, AuthError> {
    let rows = sqlx::query(
        r#"
        SELECT file_category_id, name, is_active, created_at
        FROM dmsapp.file_category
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
        out.push(FileCategoryListRow {
            file_category_id: r
                .try_get("file_category_id")
                .map_err(|_| AuthError::DatabaseError)?,
            name: r.try_get("name").map_err(|_| AuthError::DatabaseError)?,
            is_active: r
                .try_get("is_active")
                .map_err(|_| AuthError::DatabaseError)?,
            created_at: r
                .try_get("created_at")
                .map_err(|_| AuthError::DatabaseError)?,
        });
    }

    Ok(out)
}

pub async fn list_by_owner_paginated(
    pool: &PgPool,
    app_user_id: i64,
    offset: i64,
    limit: i64,
) -> Result<Vec<FileCategoryListRow>, AuthError> {
    let rows = sqlx::query(
        r#"
        SELECT file_category_id, name, is_active, created_at
        FROM dmsapp.file_category
        WHERE app_user_id = $1
        ORDER BY created_at DESC
        OFFSET $2 LIMIT $3
        "#,
    )
    .bind(app_user_id)
    .bind(offset)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        out.push(FileCategoryListRow {
            file_category_id: r
                .try_get("file_category_id")
                .map_err(|_| AuthError::DatabaseError)?,
            name: r.try_get("name").map_err(|_| AuthError::DatabaseError)?,
            is_active: r
                .try_get("is_active")
                .map_err(|_| AuthError::DatabaseError)?,
            created_at: r
                .try_get("created_at")
                .map_err(|_| AuthError::DatabaseError)?,
        });
    }

    Ok(out)
}

pub async fn find_details_by_id(
    pool: &PgPool,
    file_category_id: i64,
) -> Result<Option<FileCategoryDetails>, AuthError> {
    let row = sqlx::query(
        r#"
        SELECT
            fc.file_category_id,
            fc.app_user_id,
            fc.name,
            fc.description,
            au.username as owner,
            fc.is_active,
            fc.created_at,
            fc.updated_at
        FROM dmsapp.file_category fc
        JOIN dmsapp.app_user au ON fc.app_user_id = au.app_user_id
        WHERE fc.file_category_id = $1
        "#,
    )
    .bind(file_category_id)
    .fetch_optional(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    let Some(r) = row else {
        return Ok(None);
    };

    Ok(Some(FileCategoryDetails {
        file_category_id: r
            .try_get("file_category_id")
            .map_err(|_| AuthError::DatabaseError)?,
        app_user_id: r.try_get("app_user_id").map_err(|_| AuthError::DatabaseError)?,
        name: r.try_get("name").map_err(|_| AuthError::DatabaseError)?,
        description: r.try_get("description").ok(),
        owner: r.try_get("owner").map_err(|_| AuthError::DatabaseError)?,
        is_active: r.try_get("is_active").map_err(|_| AuthError::DatabaseError)?,
        created_at: r.try_get("created_at").map_err(|_| AuthError::DatabaseError)?,
        updated_at: r.try_get("updated_at").map_err(|_| AuthError::DatabaseError)?,
    }))
}

pub async fn find_state_by_id(
    pool: &PgPool,
    file_category_id: i64,
) -> Result<Option<FileCategoryState>, AuthError> {
    let row = sqlx::query(
        r#"SELECT app_user_id, is_active FROM dmsapp.file_category WHERE file_category_id = $1"#,
    )
    .bind(file_category_id)
    .fetch_optional(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    let Some(r) = row else {
        return Ok(None);
    };

    Ok(Some(FileCategoryState {
        app_user_id: r.try_get("app_user_id").map_err(|_| AuthError::DatabaseError)?,
        is_active: r.try_get("is_active").map_err(|_| AuthError::DatabaseError)?,
    }))
}

pub async fn set_active(
    pool: &PgPool,
    file_category_id: i64,
    is_active: bool,
    updated_by: i64,
) -> Result<u64, AuthError> {
    let res = sqlx::query(
        r#"
        UPDATE dmsapp.file_category
        SET is_active = $2,
            updated_at = CURRENT_TIMESTAMP,
            updated_by = $3
        WHERE file_category_id = $1
        "#,
    )
    .bind(file_category_id)
    .bind(is_active)
    .bind(updated_by)
    .execute(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    Ok(res.rows_affected())
}
