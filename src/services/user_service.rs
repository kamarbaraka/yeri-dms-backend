use base64::{engine::general_purpose, Engine as _};
use sqlx::PgPool;

use crate::{
    config::app_config::AppConfig,
    domain::errors::auth_error::AuthError,
    integrations::alfresco::client::{AlfrescoApiError, CreatePersonPayload},
    repositories::{app_user_repository, role_repository, user_repository},
    AppState,
};

#[derive(Debug, thiserror::Error)]
pub enum UserError {
    #[error("validation")]
    Validation(String),

    #[error("forbidden")]
    Forbidden,

    #[error("not_found")]
    NotFound,

    #[error("unauthorized")]
    Unauthorized,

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

#[derive(Debug, Clone)]
pub struct CreateUserInput {
    pub username: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub email: String,
    pub description: Option<String>,
    pub password: String,
    pub user_role_ids: Vec<i64>,
}

pub async fn create_user(
    state: &AppState,
    authenticated_user_id: i64,
    input: CreateUserInput,
) -> Result<(), UserError> {
    ensure_admin(&state.db_pool, authenticated_user_id).await?;

    if input.username.trim().is_empty() {
        return Err(UserError::Validation("username is required".to_string()));
    }

    if input.password.trim().is_empty() {
        return Err(UserError::Validation("password is required".to_string()));
    }

    if input.user_role_ids.is_empty() {
        return Err(UserError::Validation("user_role_ids is required".to_string()));
    }

    let exists = user_repository::username_exists(&state.db_pool, &input.username)
        .await
        .map_err(map_auth_err)?;

    if exists {
        return Err(UserError::Validation("Username already exists".to_string()));
    }

    let existing_role_ids = user_repository::existing_role_ids(&state.db_pool, &input.user_role_ids)
        .await
        .map_err(map_auth_err)?;

    if existing_role_ids.len() != input.user_role_ids.len() {
        return Err(UserError::Validation("One or more roles do not exist".to_string()));
    }

    let admin_cmis_token = app_user_repository::get_cmis_basic_auth_token(&state.db_pool, authenticated_user_id)
        .await
        .map_err(map_auth_err)?
        .ok_or(UserError::Unauthorized)?;

    let auth_header_value = if admin_cmis_token
        .trim_start()
        .to_ascii_lowercase()
        .starts_with("basic ")
    {
        admin_cmis_token
    } else {
        format!("Basic {}", admin_cmis_token)
    };

    let bypass_ssl = state
        .config
        .should_bypass_ssl_for_host(&state.config.alfresco.host);

    let person_id = state
        .alfresco
        .create_person(
            bypass_ssl,
            &auth_header_value,
            CreatePersonPayload {
                id: input.username.clone(),
                first_name: input.first_name.clone(),
                last_name: input.last_name.clone(),
                description: input.description.clone(),
                email: input.email.clone(),
                enabled: true,
                email_notifications_enabled: true,
                password: input.password.clone(),
            },
        )
        .await
        .map_err(map_alfresco_err)?;

    let encoded = general_purpose::STANDARD.encode(format!("{}:{}", input.username, input.password));
    let new_user_basic = format!("Basic {}", encoded);

    let mut tx = state
        .db_pool
        .begin()
        .await
        .map_err(|_| UserError::System)?;

    let new_user_id = user_repository::insert_user_returning_id(
        &mut *tx,
        &input.username,
        input.first_name.as_deref(),
        input.last_name.as_deref(),
        &input.email,
        input.description.as_deref(),
        &input.password,
        &person_id,
        &new_user_basic,
        authenticated_user_id,
    )
    .await
    .map_err(map_auth_err)?;

    user_repository::insert_users_roles(
        &mut tx,
        new_user_id,
        &input.user_role_ids,
        authenticated_user_id,
    )
    .await
    .map_err(map_auth_err)?;

    tx.commit().await.map_err(|_| UserError::System)?;

    Ok(())
}

pub async fn list_users(
    pool: &PgPool,
    authenticated_user_id: i64,
    page: i64,
    page_size: i64,
) -> Result<ListResult<user_repository::UserListRow>, UserError> {
    ensure_admin(pool, authenticated_user_id).await?;

    let page = if page < 1 { 1 } else { page };
    let page_size = if page_size < 1 { 10 } else { page_size.min(100) };
    let offset = (page - 1) * page_size;

    let total_items = user_repository::count_active_users(pool)
        .await
        .map_err(map_auth_err)?;

    let total_pages = ((total_items + page_size - 1) / page_size).max(1);

    let items = user_repository::list_active_users_paginated(pool, offset, page_size)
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

pub async fn get_user_details(
    pool: &PgPool,
    authenticated_user_id: i64,
    is_admin_claim: bool,
    requested_user_id: i64,
) -> Result<user_repository::UserDetails, UserError> {
    if authenticated_user_id != requested_user_id {
        if is_admin_claim {
            ensure_admin(pool, authenticated_user_id).await?;
        } else {
            return Err(UserError::Forbidden);
        }
    }

    user_repository::find_user_details_by_id(pool, requested_user_id)
        .await
        .map_err(map_auth_err)?
        .ok_or(UserError::NotFound)
}

pub async fn suspend_user(
    pool: &PgPool,
    authenticated_user_id: i64,
    target_user_id: i64,
) -> Result<(), UserError> {
    ensure_admin(pool, authenticated_user_id).await?;

    let rows = user_repository::set_user_active(pool, target_user_id, false, authenticated_user_id)
        .await
        .map_err(map_auth_err)?;

    if rows != 1 {
        return Err(UserError::NotFound);
    }

    Ok(())
}

pub async fn activate_user(
    pool: &PgPool,
    authenticated_user_id: i64,
    target_user_id: i64,
) -> Result<(), UserError> {
    ensure_admin(pool, authenticated_user_id).await?;

    let rows = user_repository::set_user_active(pool, target_user_id, true, authenticated_user_id)
        .await
        .map_err(map_auth_err)?;

    if rows != 1 {
        return Err(UserError::NotFound);
    }

    Ok(())
}

async fn ensure_admin(pool: &PgPool, authenticated_user_id: i64) -> Result<(), UserError> {
    let is_admin = role_repository::is_admin_user(pool, authenticated_user_id)
        .await
        .map_err(map_auth_err)?;

    if !is_admin {
        return Err(UserError::Forbidden);
    }

    Ok(())
}

fn map_auth_err(e: AuthError) -> UserError {
    match e {
        AuthError::DatabaseError => UserError::System,
        _ => UserError::System,
    }
}

fn map_alfresco_err(e: AlfrescoApiError) -> UserError {
    match e {
        AlfrescoApiError::Unauthorized => UserError::Unauthorized,
        AlfrescoApiError::Conflict => UserError::Validation("Alfresco user already exists".to_string()),
        AlfrescoApiError::UnexpectedStatus(_) => UserError::System,
        AlfrescoApiError::Http => UserError::System,
        AlfrescoApiError::InvalidResponse => UserError::System,
    }
}

#[allow(dead_code)]
fn _config<'a>(state: &'a AppState) -> &'a AppConfig {
    &state.config
}
