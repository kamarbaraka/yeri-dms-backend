use crate::{
    domain::errors::auth_error::AuthError,
    repositories::file_category_repository,
};
use sqlx::PgPool;

#[derive(Debug, thiserror::Error)]
pub enum FileCategoryError {
    #[error("category_exists")]
    CategoryExists,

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

pub async fn create_file_category(
    pool: &PgPool,
    app_user_id: i64,
    name: &str,
    description: Option<&str>,
) -> Result<(), FileCategoryError> {
    let inserted = file_category_repository::insert(pool, app_user_id, name, description)
        .await
        .map_err(map_auth_err)?;

    if inserted.is_none() {
        return Err(FileCategoryError::CategoryExists);
    }

    Ok(())
}

pub async fn list_file_categories(
    pool: &PgPool,
    app_user_id: i64,
    is_admin: bool,
    page: i64,
    page_size: i64,
) -> Result<ListResult<file_category_repository::FileCategoryListRow>, FileCategoryError> {
    let page = if page < 1 { 1 } else { page };
    let page_size = if page_size < 1 { 10 } else { page_size.min(100) };
    let offset = (page - 1) * page_size;

    let total_items = if is_admin {
        file_category_repository::count_all(pool)
            .await
            .map_err(map_auth_err)?
    } else {
        file_category_repository::count_by_owner(pool, app_user_id)
            .await
            .map_err(map_auth_err)?
    };

    let total_pages = ((total_items + page_size - 1) / page_size).max(1);

    let items = if is_admin {
        file_category_repository::list_all_paginated(pool, offset, page_size)
            .await
            .map_err(map_auth_err)?
    } else {
        file_category_repository::list_by_owner_paginated(pool, app_user_id, offset, page_size)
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

pub async fn get_file_category_details(
    pool: &PgPool,
    app_user_id: i64,
    is_admin: bool,
    file_category_id: i64,
) -> Result<file_category_repository::FileCategoryDetails, FileCategoryError> {
    let fc = file_category_repository::find_details_by_id(pool, file_category_id)
        .await
        .map_err(map_auth_err)?
        .ok_or(FileCategoryError::NotFound)?;

    if !is_admin && fc.app_user_id != app_user_id {
        return Err(FileCategoryError::Forbidden);
    }

    Ok(fc)
}

pub async fn suspend_file_category(
    pool: &PgPool,
    app_user_id: i64,
    is_admin: bool,
    file_category_id: i64,
) -> Result<(), FileCategoryError> {
    let state = file_category_repository::find_state_by_id(pool, file_category_id)
        .await
        .map_err(map_auth_err)?
        .ok_or(FileCategoryError::NotFound)?;

    if !is_admin && state.app_user_id != app_user_id {
        return Err(FileCategoryError::Forbidden);
    }

    if !state.is_active {
        return Err(FileCategoryError::InvalidState);
    }

    let rows = file_category_repository::set_active(pool, file_category_id, false, app_user_id)
        .await
        .map_err(map_auth_err)?;

    if rows != 1 {
        return Err(FileCategoryError::NotFound);
    }

    Ok(())
}

pub async fn activate_file_category(
    pool: &PgPool,
    app_user_id: i64,
    is_admin: bool,
    file_category_id: i64,
) -> Result<(), FileCategoryError> {
    let state = file_category_repository::find_state_by_id(pool, file_category_id)
        .await
        .map_err(map_auth_err)?
        .ok_or(FileCategoryError::NotFound)?;

    if !is_admin && state.app_user_id != app_user_id {
        return Err(FileCategoryError::Forbidden);
    }

    if state.is_active {
        return Err(FileCategoryError::InvalidState);
    }

    let rows = file_category_repository::set_active(pool, file_category_id, true, app_user_id)
        .await
        .map_err(map_auth_err)?;

    if rows != 1 {
        return Err(FileCategoryError::NotFound);
    }

    Ok(())
}

fn map_auth_err(e: AuthError) -> FileCategoryError {
    match e {
        AuthError::DatabaseError => FileCategoryError::System,
        _ => FileCategoryError::System,
    }
}
