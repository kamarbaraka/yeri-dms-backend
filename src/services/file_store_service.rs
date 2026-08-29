use crate::{
    config::app_config::AppConfig,
    domain::errors::auth_error::AuthError,
    repositories::{
        file_category_repository, file_group_repository, file_store_repository,
    },
};
use sqlx::PgPool;
use std::path::{Path, PathBuf};
use tokio::fs::OpenOptions;
use tokio::io::AsyncWriteExt;

#[derive(Debug, thiserror::Error)]
pub enum FileStoreError {
    #[error("file_exists")]
    FileExists,

    #[error("forbidden")]
    Forbidden,

    #[error("not_found")]
    NotFound,

    #[error("invalid_state")]
    InvalidState,

    #[error("invalid_file_name")]
    InvalidFileName,

    #[error("system")]
    System,
}

#[derive(Debug, Clone)]
pub struct PaginationMeta {
    pub current_page: i64,
    pub page_size: i64,
    pub total_pages: i64,
    pub total_items: i64,
}

#[derive(Debug, Clone)]
pub struct ListResult<T> {
    pub items: Vec<T>,
    pub pagination: PaginationMeta,
}

pub async fn upload_file(
    config: &AppConfig,
    pool: &PgPool,
    app_user_id: i64,
    is_admin: bool,
    file_name: &str,
    description: Option<&str>,
    tags: Option<&str>,
    file_group_id: i64,
    file_category_id: Option<i64>,
    temp_file_path: &Path,
) -> Result<i64, FileStoreError> {
    let group = file_group_repository::find_upload_target_by_id(pool, file_group_id)
        .await
        .map_err(map_auth_err)?
        .ok_or(FileStoreError::NotFound)?;

    if !group.is_active {
        return Err(FileStoreError::InvalidState);
    }

    if !is_admin && group.app_user_id != app_user_id {
        return Err(FileStoreError::Forbidden);
    }

    if let Some(cat_id) = file_category_id {
        let cat_state = file_category_repository::find_state_by_id(pool, cat_id)
            .await
            .map_err(map_auth_err)?
            .ok_or(FileStoreError::NotFound)?;

        if !cat_state.is_active {
            return Err(FileStoreError::InvalidState);
        }
    }

    let exists = file_store_repository::exists_active_by_name_in_group(pool, file_group_id, file_name)
        .await
        .map_err(map_auth_err)?;

    if exists {
        return Err(FileStoreError::FileExists);
    }

    let safe_file_name = Path::new(file_name)
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or(FileStoreError::InvalidFileName)?;

    if safe_file_name.is_empty() || safe_file_name.contains('/') || safe_file_name.contains('\\') {
        return Err(FileStoreError::InvalidFileName);
    }

    let group_rel = group.cmis_path.trim();
    let group_rel = group_rel.strip_prefix('/').unwrap_or(group_rel);
    if group_rel.contains("..") {
        return Err(FileStoreError::System);
    }

    let group_dir = config.dms.root_dir.join(group_rel);
    let dest_path: PathBuf = group_dir.join(safe_file_name);
    let dest_rel_url = format!("/{}/{}", group_rel.trim_end_matches('/'), safe_file_name);

    let md = tokio::fs::metadata(temp_file_path)
        .await
        .map_err(|_| FileStoreError::System)?;
    let file_size: i64 = md.len().try_into().map_err(|_| FileStoreError::System)?;

    let inferred = infer::get_from_path(temp_file_path)
        .ok()
        .flatten()
        .map(|t| t.mime_type().to_string())
        .unwrap_or_else(|| "application/octet-stream".to_string());

    let object_uuid = uuid::Uuid::new_v4();
    let object_id = object_uuid.to_string();
    let cmis_store = "fs";
    let placeholder_url = format!("/pending/{}", object_id);

    let mut tx = pool.begin().await.map_err(|_| FileStoreError::System)?;

    let file_store_id = file_store_repository::insert(
        &mut *tx,
        app_user_id,
        file_group_id,
        file_category_id,
        safe_file_name,
        description,
        tags,
        &inferred,
        file_size,
        &placeholder_url,
        safe_file_name,
        safe_file_name,
        object_uuid,
        cmis_store,
    )
    .await
    .map_err(map_auth_err)?;

    tokio::fs::create_dir_all(&group_dir)
        .await
        .map_err(|_| FileStoreError::System)?;

    let mut dest = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&dest_path)
        .await
        .map_err(|_| FileStoreError::FileExists)?;

    let mut src = tokio::fs::File::open(temp_file_path)
        .await
        .map_err(|_| FileStoreError::System)?;

    if tokio::io::copy(&mut src, &mut dest)
        .await
        .map_err(|_| FileStoreError::System)?
        != md.len()
    {
        let _ = tokio::fs::remove_file(&dest_path).await;
        let _ = tx.rollback().await;
        return Err(FileStoreError::System);
    }

    if dest.flush().await.is_err() {
        let _ = tokio::fs::remove_file(&dest_path).await;
        let _ = tx.rollback().await;
        return Err(FileStoreError::System);
    }

    file_store_repository::set_file_url(&mut *tx, file_store_id, &dest_rel_url, app_user_id)
        .await
        .map_err(map_auth_err)?;

    if let Err(_) = tx.commit().await {
        let _ = tokio::fs::remove_file(&dest_path).await;
        return Err(FileStoreError::System);
    }

    Ok(file_store_id)
}

pub async fn list_files(
    pool: &PgPool,
    app_user_id: i64,
    is_admin: bool,
    page: i64,
    page_size: i64,
) -> Result<ListResult<file_store_repository::FileStoreListRow>, FileStoreError> {
    let page = if page < 1 { 1 } else { page };
    let page_size = if page_size < 1 { 10 } else { page_size.min(100) };
    let offset = (page - 1) * page_size;

    let total_items = if is_admin {
        file_store_repository::count_active_all(pool)
            .await
            .map_err(map_auth_err)?
    } else {
        file_store_repository::count_active_by_owner(pool, app_user_id)
            .await
            .map_err(map_auth_err)?
    };

    let total_pages = ((total_items + page_size - 1) / page_size).max(1);

    let items = if is_admin {
        file_store_repository::list_active_all_paginated(pool, offset, page_size)
            .await
            .map_err(map_auth_err)?
    } else {
        file_store_repository::list_active_by_owner_paginated(pool, app_user_id, offset, page_size)
            .await
            .map_err(map_auth_err)?
    };

    Ok(ListResult {
        items,
        pagination: PaginationMeta {
            current_page: page,
            page_size,
            total_pages,
            total_items,
        },
    })
}

pub async fn get_file_details(
    _config: &AppConfig,
    pool: &PgPool,
    app_user_id: i64,
    is_admin: bool,
    file_store_id: i64,
) -> Result<file_store_repository::FileStoreDetails, FileStoreError> {
    let file = file_store_repository::find_details_active_by_id(pool, file_store_id)
        .await
        .map_err(map_auth_err)?
        .ok_or(FileStoreError::NotFound)?;

    if !is_admin && file.app_user_id != app_user_id {
        return Err(FileStoreError::Forbidden);
    }

    Ok(file)
}

pub async fn delete_file(
    pool: &PgPool,
    app_user_id: i64,
    is_admin: bool,
    file_store_id: i64,
) -> Result<(), FileStoreError> {
    let state = file_store_repository::find_state_by_id(pool, file_store_id)
        .await
        .map_err(map_auth_err)?
        .ok_or(FileStoreError::NotFound)?;

    if !state.is_active {
        return Err(FileStoreError::InvalidState);
    }

    if !is_admin && state.app_user_id != app_user_id {
        return Err(FileStoreError::Forbidden);
    }

    let rows = file_store_repository::soft_delete(pool, file_store_id, app_user_id)
        .await
        .map_err(map_auth_err)?;

    if rows != 1 {
        return Err(FileStoreError::NotFound);
    }

    Ok(())
}

fn map_auth_err(e: AuthError) -> FileStoreError {
    match e {
        AuthError::DatabaseError => FileStoreError::System,
        _ => FileStoreError::System,
    }
}
