use crate::{
    config::app_config::AppConfig,
    domain::errors::auth_error::AuthError,
    integrations::alfresco::cmis_client::{CmisClient, CmisError},
    repositories::{
        app_user_repository, file_category_repository, file_group_repository, file_store_repository,
    },
};
use reqwest::multipart;
use sqlx::PgPool;

#[derive(Debug, thiserror::Error)]
pub enum FileStoreError {
    #[error("file_exists")]
    FileExists,

    #[error("unauthorized")]
    Unauthorized,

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

pub async fn upload_file(
    config: &AppConfig,
    pool: &PgPool,
    http: reqwest::Client,
    app_user_id: i64,
    is_admin: bool,
    file_name: &str,
    description: Option<&str>,
    tags: Option<&str>,
    file_group_id: i64,
    file_category_id: Option<i64>,
    file_part: multipart::Part,
) -> Result<(), FileStoreError> {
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

    let cmis_token = app_user_repository::get_cmis_basic_auth_token(pool, app_user_id)
        .await
        .map_err(map_auth_err)?
        .ok_or(FileStoreError::Unauthorized)?;

    let cmis = CmisClient::new(http, config);

    let uploaded = cmis
        .upload_document(&cmis_token, &group.cmis_path, file_name, file_part)
        .await
        .map_err(map_cmis_err)?;

    let cmis_path = group.cmis_path.trim_matches('/');
    let file_url = if cmis_path.is_empty() {
        format!(
            "/alfresco/api/-default-/public/cmis/versions/1.1/browser/root/{}",
            uploaded.cmis_stream_name
        )
    } else {
        format!(
            "/alfresco/api/-default-/public/cmis/versions/1.1/browser/root/{}/{}",
            cmis_path,
            uploaded.cmis_stream_name
        )
    };

    file_store_repository::insert(
        pool,
        app_user_id,
        file_group_id,
        file_category_id,
        file_name,
        description,
        tags,
        &uploaded.file_type,
        uploaded.file_size,
        &file_url,
        &uploaded.cmis_stream_name,
        &uploaded.cmis_name,
        &uploaded.cmis_object_id,
        &uploaded.cmis_store,
    )
    .await
    .map_err(map_auth_err)?;

    Ok(())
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
    config: &AppConfig,
    pool: &PgPool,
    app_user_id: i64,
    is_admin: bool,
    file_store_id: i64,
) -> Result<FileDetailsWithAccessToken, FileStoreError> {
    let mut file = file_store_repository::find_details_active_by_id(pool, file_store_id)
        .await
        .map_err(map_auth_err)?
        .ok_or(FileStoreError::NotFound)?;

    if !is_admin && file.app_user_id != app_user_id {
        return Err(FileStoreError::Forbidden);
    }

    let host = config.alfresco_base_url();
    file.file_url = format!("{}{}", host.trim_end_matches('/'), file.file_url);

    let token = app_user_repository::get_cmis_basic_auth_token(pool, app_user_id)
        .await
        .map_err(map_auth_err)?
        .ok_or(FileStoreError::Unauthorized)?;

    Ok(FileDetailsWithAccessToken {
        file,
        file_access_token: token,
    })
}

#[derive(Debug, Clone)]
pub struct FileDetailsWithAccessToken {
    pub file: file_store_repository::FileStoreDetails,
    pub file_access_token: String,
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

fn map_cmis_err(e: CmisError) -> FileStoreError {
    match e {
        CmisError::Unauthorized => FileStoreError::Unauthorized,
        CmisError::Conflict => FileStoreError::FileExists,
        CmisError::UnexpectedStatus(_) => FileStoreError::System,
        CmisError::Http => FileStoreError::System,
        CmisError::InvalidResponse => FileStoreError::System,
    }
}
