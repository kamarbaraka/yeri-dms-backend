use chrono::{DateTime, Utc};
use sqlx::{Executor, PgPool, Postgres, Row};
use uuid::Uuid;

use crate::domain::errors::auth_error::AuthError;

#[derive(Debug, Clone)]
pub struct FileGroupListRow {
    pub file_group_id: i64,
    pub name: String,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct FileGroupDetails {
    pub file_group_id: i64,
    pub app_user_id: i64,
    pub name: String,
    pub description: Option<String>,
    pub owner: String,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct FileGroupState {
    pub app_user_id: i64,
    pub is_active: bool,
}

#[derive(Debug, Clone)]
pub struct FileGroupUploadTarget {
    pub app_user_id: i64,
    pub is_active: bool,
    pub cmis_path: String,
}

pub async fn insert<'e, E>(
    executor: E,
    app_user_id: i64,
    name: &str,
    description: Option<&str>,
    cmis_object_id: Uuid,
    cmis_path: &str,
    cmis_name: &str,
) -> Result<Option<i64>, AuthError>
where
    E: Executor<'e, Database = Postgres>,
{
    let row = sqlx::query(
        r#"
        INSERT INTO dmsapp.file_group (
            app_user_id,
            name,
            description,
            cmis_object_id,
            cmis_path,
            cmis_name,
            created_by,
            updated_by
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        ON CONFLICT (name) DO NOTHING
        RETURNING file_group_id
        "#,
    )
    .bind(app_user_id)
    .bind(name)
    .bind(description)
    .bind(cmis_object_id)
    .bind(cmis_path)
    .bind(cmis_name)
    .bind(app_user_id)
    .bind(app_user_id)
    .fetch_optional(executor)
    .await
    .map_err(|e| {
        tracing::error!(
            event = "file_group_insert_failed",
            app_user_id,
            name = %name,
            error = %e,
            "File group insert failed"
        );
        AuthError::DatabaseError
    })?;

    let Some(row) = row else {
        return Ok(None);
    };

    row.try_get::<i64, _>("file_group_id")
        .map(Some)
        .map_err(|_| AuthError::DatabaseError)
}

pub async fn count_all(pool: &PgPool) -> Result<i64, AuthError> {
    let row = sqlx::query(r#"SELECT COUNT(*)::bigint as total FROM dmsapp.file_group"#)
        .fetch_one(pool)
        .await
        .map_err(|_| AuthError::DatabaseError)?;

    row.try_get::<i64, _>("total").map_err(|_| AuthError::DatabaseError)
}

pub async fn count_by_owner(pool: &PgPool, app_user_id: i64) -> Result<i64, AuthError> {
    let row = sqlx::query(r#"SELECT COUNT(*)::bigint as total FROM dmsapp.file_group WHERE app_user_id = $1"#)
        .bind(app_user_id)
        .fetch_one(pool)
        .await
        .map_err(|_| AuthError::DatabaseError)?;

    row.try_get::<i64, _>("total").map_err(|_| AuthError::DatabaseError)
}

pub async fn list_all_paginated(
    pool: &PgPool,
    offset: i64,
    limit: i64,
) -> Result<Vec<FileGroupListRow>, AuthError> {
    let rows = sqlx::query(
        r#"
        SELECT file_group_id, name, is_active, created_at
        FROM dmsapp.file_group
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
        out.push(FileGroupListRow {
            file_group_id: r.try_get("file_group_id").map_err(|_| AuthError::DatabaseError)?,
            name: r.try_get("name").map_err(|_| AuthError::DatabaseError)?,
            is_active: r.try_get("is_active").map_err(|_| AuthError::DatabaseError)?,
            created_at: r.try_get("created_at").map_err(|_| AuthError::DatabaseError)?,
        });
    }
    Ok(out)
}

pub async fn list_by_owner_paginated(
    pool: &PgPool,
    app_user_id: i64,
    offset: i64,
    limit: i64,
) -> Result<Vec<FileGroupListRow>, AuthError> {
    let rows = sqlx::query(
        r#"
        SELECT file_group_id, name, is_active, created_at
        FROM dmsapp.file_group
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
        out.push(FileGroupListRow {
            file_group_id: r.try_get("file_group_id").map_err(|_| AuthError::DatabaseError)?,
            name: r.try_get("name").map_err(|_| AuthError::DatabaseError)?,
            is_active: r.try_get("is_active").map_err(|_| AuthError::DatabaseError)?,
            created_at: r.try_get("created_at").map_err(|_| AuthError::DatabaseError)?,
        });
    }
    Ok(out)
}

pub async fn find_details_by_id(pool: &PgPool, file_group_id: i64) -> Result<Option<FileGroupDetails>, AuthError> {
    let row = sqlx::query(
        r#"
        SELECT
            fg.file_group_id,
            fg.app_user_id,
            fg.name,
            fg.description,
            au.username as owner,
            fg.is_active,
            fg.created_at,
            fg.updated_at
        FROM dmsapp.file_group fg
        JOIN dmsapp.app_user au ON fg.app_user_id = au.app_user_id
        WHERE fg.file_group_id = $1
        "#,
    )
    .bind(file_group_id)
    .fetch_optional(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    let Some(r) = row else { return Ok(None); };

    Ok(Some(FileGroupDetails {
        file_group_id: r.try_get("file_group_id").map_err(|_| AuthError::DatabaseError)?,
        app_user_id: r.try_get("app_user_id").map_err(|_| AuthError::DatabaseError)?,
        name: r.try_get("name").map_err(|_| AuthError::DatabaseError)?,
        description: r.try_get("description").ok(),
        owner: r.try_get("owner").map_err(|_| AuthError::DatabaseError)?,
        is_active: r.try_get("is_active").map_err(|_| AuthError::DatabaseError)?,
        created_at: r.try_get("created_at").map_err(|_| AuthError::DatabaseError)?,
        updated_at: r.try_get("updated_at").map_err(|_| AuthError::DatabaseError)?,
    }))
}

pub async fn find_state_by_id(pool: &PgPool, file_group_id: i64) -> Result<Option<FileGroupState>, AuthError> {
    let row = sqlx::query(
        r#"SELECT app_user_id, is_active FROM dmsapp.file_group WHERE file_group_id = $1"#,
    )
    .bind(file_group_id)
    .fetch_optional(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    let Some(r) = row else { return Ok(None); };

    Ok(Some(FileGroupState {
        app_user_id: r.try_get("app_user_id").map_err(|_| AuthError::DatabaseError)?,
        is_active: r.try_get("is_active").map_err(|_| AuthError::DatabaseError)?,
    }))
}

pub async fn find_upload_target_by_id(
    pool: &PgPool,
    file_group_id: i64,
) -> Result<Option<FileGroupUploadTarget>, AuthError> {
    let row = sqlx::query(
        r#"SELECT app_user_id, is_active, cmis_path FROM dmsapp.file_group WHERE file_group_id = $1"#,
    )
    .bind(file_group_id)
    .fetch_optional(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    let Some(r) = row else { return Ok(None); };

    Ok(Some(FileGroupUploadTarget {
        app_user_id: r.try_get("app_user_id").map_err(|_| AuthError::DatabaseError)?,
        is_active: r.try_get("is_active").map_err(|_| AuthError::DatabaseError)?,
        cmis_path: r.try_get("cmis_path").map_err(|_| AuthError::DatabaseError)?,
    }))
}

pub async fn set_active(
    pool: &PgPool,
    file_group_id: i64,
    is_active: bool,
    updated_by: i64,
) -> Result<u64, AuthError> {
    let res = sqlx::query(
        r#"
        UPDATE dmsapp.file_group
        SET is_active = $2,
            updated_at = now(),
            updated_by = $3
        WHERE file_group_id = $1
        "#,
    )
    .bind(file_group_id)
    .bind(is_active)
    .bind(updated_by)
    .execute(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    Ok(res.rows_affected())
}
