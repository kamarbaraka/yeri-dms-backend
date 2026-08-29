use chrono::{DateTime, Utc};
use sqlx::{Executor, PgPool, Postgres, Row};
use uuid::Uuid;

use crate::domain::errors::auth_error::AuthError;

#[derive(Debug, Clone)]
pub struct FileStoreListRow {
    pub file_store_id: i64,
    pub group: String,
    pub category: Option<String>,
    pub tags: Option<String>,
    pub name: String,
    pub file_type: String,
    pub owner: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct FileStoreDetails {
    pub file_store_id: i64,
    pub app_user_id: i64,
    pub name: String,
    pub file_type: String,
    pub file_size: i64,
    pub description: Option<String>,
    pub group: String,
    pub owner: String,
    pub category: Option<String>,
    pub tags: Option<String>,
    pub file_url: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct FileStoreState {
    pub app_user_id: i64,
    pub is_active: bool,
}

pub async fn exists_active_by_name_in_group(
    pool: &PgPool,
    file_group_id: i64,
    name: &str,
) -> Result<bool, AuthError> {
    let row = sqlx::query(
        r#"
        SELECT 1 as exists_flag
        FROM dmsapp.file_store
        WHERE file_group_id = $1
          AND name = $2
          AND is_active = TRUE
        LIMIT 1
        "#,
    )
    .bind(file_group_id)
    .bind(name)
    .fetch_optional(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    Ok(row.is_some())
}

pub async fn insert<'e, E>(
    executor: E,
    app_user_id: i64,
    file_group_id: i64,
    file_category_id: Option<i64>,
    name: &str,
    description: Option<&str>,
    tags: Option<&str>,
    file_type: &str,
    file_size: i64,
    file_url: &str,
    cmis_stream_name: &str,
    cmis_name: &str,
    cmis_object_id: Uuid,
    cmis_store: &str,
) -> Result<i64, AuthError>
where
    E: Executor<'e, Database = Postgres>,
{
    let row = sqlx::query(
        r#"
        INSERT INTO dmsapp.file_store (
            app_user_id,
            file_group_id,
            file_category_id,
            name,
            description,
            tags,
            file_type,
            file_size,
            file_url,
            cmis_stream_name,
            cmis_name,
            cmis_object_id,
            cmis_store,
            created_by,
            updated_by
        ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15)
        RETURNING file_store_id
        "#,
    )
    .bind(app_user_id)
    .bind(file_group_id)
    .bind(file_category_id)
    .bind(name)
    .bind(description)
    .bind(tags)
    .bind(file_type)
    .bind(file_size)
    .bind(file_url)
    .bind(cmis_stream_name)
    .bind(cmis_name)
    .bind(cmis_object_id)
    .bind(cmis_store)
    .bind(app_user_id)
    .bind(app_user_id)
    .fetch_one(executor)
    .await
    .map_err(|e| {
        tracing::error!(
            event = "file_store_insert_failed",
            app_user_id,
            file_group_id,
            name = %name,
            error = %e,
            "File store insert failed"
        );
        AuthError::DatabaseError
    })?;

    row.try_get::<i64, _>("file_store_id")
        .map_err(|_| AuthError::DatabaseError)
}

pub async fn set_file_url<'e, E>(
    executor: E,
    file_store_id: i64,
    file_url: &str,
    updated_by: i64,
) -> Result<u64, AuthError>
where
    E: Executor<'e, Database = Postgres>,
{
    let res = sqlx::query(
        r#"
        UPDATE dmsapp.file_store
        SET file_url = $2,
            updated_at = CURRENT_TIMESTAMP,
            updated_by = $3
        WHERE file_store_id = $1
        "#,
    )
    .bind(file_store_id)
    .bind(file_url)
    .bind(updated_by)
    .execute(executor)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    Ok(res.rows_affected())
}

pub async fn count_active_all(pool: &PgPool) -> Result<i64, AuthError> {
    let row = sqlx::query(
        r#"SELECT COUNT(*)::bigint as total FROM dmsapp.file_store WHERE is_active = TRUE"#,
    )
    .fetch_one(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    row.try_get::<i64, _>("total").map_err(|_| AuthError::DatabaseError)
}

pub async fn count_active_by_owner(pool: &PgPool, app_user_id: i64) -> Result<i64, AuthError> {
    let row = sqlx::query(
        r#"SELECT COUNT(*)::bigint as total FROM dmsapp.file_store WHERE app_user_id = $1 AND is_active = TRUE"#,
    )
    .bind(app_user_id)
    .fetch_one(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    row.try_get::<i64, _>("total").map_err(|_| AuthError::DatabaseError)
}

pub async fn list_active_all_paginated(
    pool: &PgPool,
    offset: i64,
    limit: i64,
) -> Result<Vec<FileStoreListRow>, AuthError> {
    let rows = sqlx::query(
        r#"
        SELECT
            fs.file_store_id,
            fs.file_group_id,
            fs.file_category_id,
            fg.name as group_name,
            fc.name as category_name,
            fs.tags,
            fs.name,
            fs.file_type,
            au.username as owner,
            fs.is_active,
            fs.created_at
        FROM dmsapp.file_store fs
        JOIN dmsapp.file_group fg ON fs.file_group_id = fg.file_group_id
        LEFT JOIN dmsapp.file_category fc ON fs.file_category_id = fc.file_category_id
        JOIN dmsapp.app_user au ON fs.app_user_id = au.app_user_id
        WHERE fs.is_active = TRUE
        ORDER BY fs.created_at DESC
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
        out.push(FileStoreListRow {
            file_store_id: r.try_get("file_store_id").map_err(|_| AuthError::DatabaseError)?,
            group: r.try_get("group_name").map_err(|_| AuthError::DatabaseError)?,
            category: r.try_get("category_name").ok(),
            tags: r.try_get("tags").ok(),
            name: r.try_get("name").map_err(|_| AuthError::DatabaseError)?,
            file_type: r.try_get("file_type").map_err(|_| AuthError::DatabaseError)?,
            owner: r.try_get("owner").map_err(|_| AuthError::DatabaseError)?,
            created_at: r.try_get("created_at").map_err(|_| AuthError::DatabaseError)?,
        });
    }

    Ok(out)
}

pub async fn list_active_by_owner_paginated(
    pool: &PgPool,
    app_user_id: i64,
    offset: i64,
    limit: i64,
) -> Result<Vec<FileStoreListRow>, AuthError> {
    let rows = sqlx::query(
        r#"
        SELECT
            fs.file_store_id,
            fs.file_group_id,
            fs.file_category_id,
            fg.name as group_name,
            fc.name as category_name,
            fs.tags,
            fs.name,
            fs.file_type,
            au.username as owner,
            fs.is_active,
            fs.created_at
        FROM dmsapp.file_store fs
        JOIN dmsapp.file_group fg ON fs.file_group_id = fg.file_group_id
        LEFT JOIN dmsapp.file_category fc ON fs.file_category_id = fc.file_category_id
        JOIN dmsapp.app_user au ON fs.app_user_id = au.app_user_id
        WHERE fs.app_user_id = $1
          AND fs.is_active = TRUE
        ORDER BY fs.created_at DESC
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
        out.push(FileStoreListRow {
            file_store_id: r.try_get("file_store_id").map_err(|_| AuthError::DatabaseError)?,
            group: r.try_get("group_name").map_err(|_| AuthError::DatabaseError)?,
            category: r.try_get("category_name").ok(),
            tags: r.try_get("tags").ok(),
            name: r.try_get("name").map_err(|_| AuthError::DatabaseError)?,
            file_type: r.try_get("file_type").map_err(|_| AuthError::DatabaseError)?,
            owner: r.try_get("owner").map_err(|_| AuthError::DatabaseError)?,
            created_at: r.try_get("created_at").map_err(|_| AuthError::DatabaseError)?,
        });
    }

    Ok(out)
}

pub async fn find_details_active_by_id(
    pool: &PgPool,
    file_store_id: i64,
) -> Result<Option<FileStoreDetails>, AuthError> {
    let row = sqlx::query(
        r#"
        SELECT
            fs.file_store_id,
            fs.app_user_id,
            fs.name,
            fs.file_type,
            fs.file_size,
            fs.description,
            fg.name as group_name,
            au.username as owner,
            fc.name as category_name,
            fs.tags,
            fs.file_url,
            fs.is_active,
            fs.created_at,
            fs.updated_at
        FROM dmsapp.file_store fs
        JOIN dmsapp.file_group fg ON fs.file_group_id = fg.file_group_id
        LEFT JOIN dmsapp.file_category fc ON fs.file_category_id = fc.file_category_id
        JOIN dmsapp.app_user au ON fs.app_user_id = au.app_user_id
        WHERE fs.file_store_id = $1
          AND fs.is_active = TRUE
        ORDER BY fs.created_at DESC
        LIMIT 1
        "#,
    )
    .bind(file_store_id)
    .fetch_optional(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    let Some(r) = row else {
        return Ok(None);
    };

    Ok(Some(FileStoreDetails {
        file_store_id: r.try_get("file_store_id").map_err(|_| AuthError::DatabaseError)?,
        app_user_id: r.try_get("app_user_id").map_err(|_| AuthError::DatabaseError)?,
        name: r.try_get("name").map_err(|_| AuthError::DatabaseError)?,
        file_type: r.try_get("file_type").map_err(|_| AuthError::DatabaseError)?,
        file_size: r.try_get("file_size").map_err(|_| AuthError::DatabaseError)?,
        description: r.try_get("description").ok(),
        group: r.try_get("group_name").map_err(|_| AuthError::DatabaseError)?,
        owner: r.try_get("owner").map_err(|_| AuthError::DatabaseError)?,
        category: r.try_get("category_name").ok(),
        tags: r.try_get("tags").ok(),
        file_url: r.try_get("file_url").map_err(|_| AuthError::DatabaseError)?,
        created_at: r.try_get("created_at").map_err(|_| AuthError::DatabaseError)?,
        updated_at: r.try_get("updated_at").map_err(|_| AuthError::DatabaseError)?,
    }))
}

pub async fn find_state_by_id(pool: &PgPool, file_store_id: i64) -> Result<Option<FileStoreState>, AuthError> {
    let row = sqlx::query(
        r#"SELECT app_user_id, is_active FROM dmsapp.file_store WHERE file_store_id = $1 ORDER BY created_at DESC LIMIT 1"#,
    )
    .bind(file_store_id)
    .fetch_optional(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    let Some(r) = row else {
        return Ok(None);
    };

    Ok(Some(FileStoreState {
        app_user_id: r.try_get("app_user_id").map_err(|_| AuthError::DatabaseError)?,
        is_active: r.try_get("is_active").map_err(|_| AuthError::DatabaseError)?,
    }))
}

pub async fn soft_delete(
    pool: &PgPool,
    file_store_id: i64,
    updated_by: i64,
) -> Result<u64, AuthError> {
    let res = sqlx::query(
        r#"
        UPDATE dmsapp.file_store
        SET is_active = FALSE,
            updated_at = CURRENT_TIMESTAMP,
            updated_by = $2
        WHERE file_store_id = $1
          AND is_active = TRUE
        "#,
    )
    .bind(file_store_id)
    .bind(updated_by)
    .execute(pool)
    .await
    .map_err(|_| AuthError::DatabaseError)?;

    Ok(res.rows_affected())
}
