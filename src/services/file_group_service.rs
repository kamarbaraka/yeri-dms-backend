use crate::{
    config::app_config::AppConfig,
    domain::errors::auth_error::AuthError,
    repositories::file_group_repository,
};
use sqlx::PgPool;
use tokio::fs;

#[derive(Debug, thiserror::Error)]
pub enum FileGroupError {
    #[error("file_group_exists")]
    FileGroupExists,

    #[error("forbidden")]
    Forbidden,

    #[error("not_found")]
    NotFound,

    #[error("invalid_state")]
    InvalidState,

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

pub async fn create_file_group(
    config: &AppConfig,
    pool: &PgPool,
    app_user_id: i64,
    name: &str,
    description: Option<&str>,
) -> Result<(), FileGroupError> {
    let object_uuid = uuid::Uuid::new_v4();
    let object_id = object_uuid.to_string();
    let rel_path = format!("/folders/{}", object_id);
    let folder_path = config
        .dms
        .root_dir
        .join("folders")
        .join(&object_id);

    let mut tx = match pool.begin().await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!(
                event = "file_group_create_tx_begin_failed",
                app_user_id,
                error = %e,
                "Failed to begin transaction"
            );
            return Err(FileGroupError::System);
        }
    };

    let inserted = file_group_repository::insert(
        &mut *tx,
        app_user_id,
        name,
        description,
        object_uuid,
        &rel_path,
        name,
    )
    .await
    .map_err(map_auth_err)?;

    if inserted.is_none() {
        tx.rollback().await.map_err(|_| FileGroupError::System)?;
        return Err(FileGroupError::FileGroupExists);
    }

    let parent = folder_path.parent().ok_or(FileGroupError::System)?;
    if let Err(e) = fs::create_dir_all(parent).await {
        tracing::error!(
            event = "file_group_create_parent_dir_failed",
            app_user_id,
            path = %parent.display(),
            error = %e,
            "Failed to create parent folder"
        );
        let _ = tx.rollback().await;
        return Err(FileGroupError::System);
    }

    if let Err(e) = fs::create_dir(&folder_path).await {
        tracing::error!(
            event = "file_group_create_dir_failed",
            app_user_id,
            path = %folder_path.display(),
            error = %e,
            "Failed to create folder"
        );
        let _ = tx.rollback().await;
        return Err(FileGroupError::System);
    }

    if let Err(e) = tx.commit().await {
        tracing::error!(
            event = "file_group_create_tx_commit_failed",
            app_user_id,
            error = %e,
            "Failed to commit transaction"
        );
        let _ = fs::remove_dir_all(&folder_path).await;
        return Err(FileGroupError::System);
    }

    Ok(())
}

pub async fn list_file_groups(
    pool: &PgPool,
    app_user_id: i64,
    is_admin: bool,
    page: i64,
    page_size: i64,
) -> Result<ListResult<file_group_repository::FileGroupListRow>, FileGroupError> {
    let page = if page < 1 { 1 } else { page };
    let page_size = if page_size < 1 { 10 } else { page_size.min(100) };
    let offset = (page - 1) * page_size;

    let total_items = if is_admin {
        file_group_repository::count_all(pool)
            .await
            .map_err(map_auth_err)?
    } else {
        file_group_repository::count_by_owner(pool, app_user_id)
            .await
            .map_err(map_auth_err)?
    };

    let total_pages = ((total_items + page_size - 1) / page_size).max(1);

    let items = if is_admin {
        file_group_repository::list_all_paginated(pool, offset, page_size)
            .await
            .map_err(map_auth_err)?
    } else {
        file_group_repository::list_by_owner_paginated(pool, app_user_id, offset, page_size)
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

pub async fn get_file_group_details(
    pool: &PgPool,
    app_user_id: i64,
    is_admin: bool,
    file_group_id: i64,
) -> Result<file_group_repository::FileGroupDetails, FileGroupError> {
    let fg = file_group_repository::find_details_by_id(pool, file_group_id)
        .await
        .map_err(map_auth_err)?
        .ok_or(FileGroupError::NotFound)?;

    if !is_admin && fg.app_user_id != app_user_id {
        return Err(FileGroupError::Forbidden);
    }

    Ok(fg)
}

pub async fn suspend_file_group(
    pool: &PgPool,
    app_user_id: i64,
    is_admin: bool,
    file_group_id: i64,
) -> Result<(), FileGroupError> {
    let state = file_group_repository::find_state_by_id(pool, file_group_id)
        .await
        .map_err(map_auth_err)?
        .ok_or(FileGroupError::NotFound)?;

    if !is_admin && state.app_user_id != app_user_id {
        return Err(FileGroupError::Forbidden);
    }

    if !state.is_active {
        return Err(FileGroupError::InvalidState);
    }

    let rows = file_group_repository::set_active(pool, file_group_id, false, app_user_id)
        .await
        .map_err(map_auth_err)?;

    if rows != 1 {
        return Err(FileGroupError::NotFound);
    }

    Ok(())
}

pub async fn activate_file_group(
    pool: &PgPool,
    app_user_id: i64,
    is_admin: bool,
    file_group_id: i64,
) -> Result<(), FileGroupError> {
    let state = file_group_repository::find_state_by_id(pool, file_group_id)
        .await
        .map_err(map_auth_err)?
        .ok_or(FileGroupError::NotFound)?;

    if !is_admin && state.app_user_id != app_user_id {
        return Err(FileGroupError::Forbidden);
    }

    if state.is_active {
        return Err(FileGroupError::InvalidState);
    }

    let rows = file_group_repository::set_active(pool, file_group_id, true, app_user_id)
        .await
        .map_err(map_auth_err)?;

    if rows != 1 {
        return Err(FileGroupError::NotFound);
    }

    Ok(())
}

fn map_auth_err(e: AuthError) -> FileGroupError {
    match e {
        AuthError::DatabaseError => FileGroupError::System,
        _ => FileGroupError::System,
    }
}
