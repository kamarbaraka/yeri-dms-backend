use sqlx::PgPool;

use crate::{
    domain::errors::auth_error::AuthError,
    repositories::role_repository,
};

#[derive(Debug, thiserror::Error)]
pub enum RoleError {
    #[error("forbidden")]
    Forbidden,

    #[error("not_found")]
    NotFound,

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

pub async fn list_roles(
    pool: &PgPool,
    authenticated_user_id: i64,
    page: i64,
    page_size: i64,
) -> Result<ListResult<role_repository::UserRoleListRow>, RoleError> {
    ensure_admin(pool, authenticated_user_id).await?;

    let page = if page < 1 { 1 } else { page };
    let page_size = if page_size < 1 { 10 } else { page_size.min(100) };
    let offset = (page - 1) * page_size;

    let total_items = role_repository::count_roles(pool)
        .await
        .map_err(map_auth_err)?;

    let total_pages = ((total_items + page_size - 1) / page_size).max(1);

    let items = role_repository::list_roles_paginated(pool, offset, page_size)
        .await
        .map_err(map_auth_err)?;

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

pub async fn get_role_details(
    pool: &PgPool,
    authenticated_user_id: i64,
    user_role_id: i64,
) -> Result<role_repository::UserRoleDetails, RoleError> {
    ensure_admin(pool, authenticated_user_id).await?;

    role_repository::find_role_by_id(pool, user_role_id)
        .await
        .map_err(map_auth_err)?
        .ok_or(RoleError::NotFound)
}

pub async fn suspend_role(
    pool: &PgPool,
    authenticated_user_id: i64,
    user_role_id: i64,
) -> Result<(), RoleError> {
    ensure_admin(pool, authenticated_user_id).await?;

    let state = role_repository::find_role_state_by_id(pool, user_role_id)
        .await
        .map_err(map_auth_err)?
        .ok_or(RoleError::NotFound)?;

    if !state.is_active {
        return Ok(());
    }

    role_repository::set_role_active(pool, user_role_id, false)
        .await
        .map_err(map_auth_err)?;

    Ok(())
}

pub async fn activate_role(
    pool: &PgPool,
    authenticated_user_id: i64,
    user_role_id: i64,
) -> Result<(), RoleError> {
    ensure_admin(pool, authenticated_user_id).await?;

    let state = role_repository::find_role_state_by_id(pool, user_role_id)
        .await
        .map_err(map_auth_err)?
        .ok_or(RoleError::NotFound)?;

    if state.is_active {
        return Ok(());
    }

    role_repository::set_role_active(pool, user_role_id, true)
        .await
        .map_err(map_auth_err)?;

    Ok(())
}

async fn ensure_admin(pool: &PgPool, authenticated_user_id: i64) -> Result<(), RoleError> {
    let is_admin = role_repository::is_admin_user(pool, authenticated_user_id)
        .await
        .map_err(map_auth_err)?;

    if !is_admin {
        return Err(RoleError::Forbidden);
    }

    Ok(())
}

fn map_auth_err(e: AuthError) -> RoleError {
    match e {
        AuthError::DatabaseError => RoleError::System,
        _ => RoleError::System,
    }
}
