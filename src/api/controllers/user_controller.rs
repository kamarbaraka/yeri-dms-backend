use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use validator::Validate;

use crate::{
    api::{
        extractors::secured_user_extractor::SecuredUser,
        extractors::validated_json::ValidatedJson,
    },
    domain::errors::api_error::ErrorResponse,
    services::user_service,
    AppState,
};

#[derive(Debug, Deserialize, Validate)]
pub struct CreateUserRequest {
    #[validate(length(min = 1, max = 60))]
    pub username: String,

    pub first_name: Option<String>,

    pub last_name: Option<String>,

    #[validate(email)]
    pub email: String,

    pub description: Option<String>,

    #[validate(length(min = 1))]
    pub password: String,

    pub user_role_ids: Vec<i64>,
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct SimpleSuccessResponse {
    pub status: &'static str,
    pub message: &'static str,
}

#[derive(Debug, Serialize)]
pub struct ListResponse {
    pub status: &'static str,
    pub data: Vec<ListItem>,
    pub meta: Meta,
}

#[derive(Debug, Serialize)]
pub struct ListItem {
    pub app_user_id: i64,
    pub username: String,
    pub roles: Vec<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Serialize)]
pub struct Meta {
    pub pagination: Pagination,
}

#[derive(Debug, Serialize)]
pub struct Pagination {
    pub current_page: i64,
    pub page_size: i64,
    pub total_pages: i64,
    pub total_items: i64,
}

#[derive(Debug, Serialize)]
pub struct RoleItem {
    pub user_role_id: i64,
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct DetailsResponse {
    pub app_user_id: i64,
    pub username: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub email: String,
    pub description: Option<String>,
    pub profile_url: String,
    pub roles: Vec<RoleItem>,
    pub is_active: bool,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

pub async fn create(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: SecuredUser,
    ValidatedJson(req): ValidatedJson<CreateUserRequest>,
) -> impl IntoResponse {
    let correlation_id = headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.trim().is_empty())
        .map(|v| v.to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    tracing::info!(
        event = "user_create_attempt",
        correlation_id = %correlation_id,
        app_user_id = user.app_user_id,
        username = %user.username,
        path = "/user/create",
        "Create user attempt"
    );

    let input = user_service::CreateUserInput {
        username: req.username,
        first_name: req.first_name,
        last_name: req.last_name,
        email: req.email,
        description: req.description,
        password: req.password,
        user_role_ids: req.user_role_ids,
    };

    let res = user_service::create_user(&state, user.app_user_id, input).await;

    match res {
        Ok(()) => (
            StatusCode::CREATED,
            Json(SimpleSuccessResponse {
                status: "success",
                message: "User created successfully",
            }),
        )
            .into_response(),
        Err(e) => {
            let (status, body) = map_error(e);
            tracing::warn!(
                event = "user_create_failure",
                correlation_id = %correlation_id,
                app_user_id = user.app_user_id,
                status = status.as_u16(),
                "Create user failure"
            );
            (status, body).into_response()
        }
    }
}

pub async fn list_all(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: SecuredUser,
    Query(q): Query<ListQuery>,
) -> impl IntoResponse {
    let correlation_id = headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.trim().is_empty())
        .map(|v| v.to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    tracing::info!(
        event = "user_list_attempt",
        correlation_id = %correlation_id,
        app_user_id = user.app_user_id,
        username = %user.username,
        path = "/user/all",
        "List users attempt"
    );

    let page = q.page.unwrap_or(1);
    let page_size = q.page_size.unwrap_or(10);

    let res = user_service::list_users(&state.db_pool, user.app_user_id, page, page_size).await;

    match res {
        Ok(r) => {
            let data = r
                .items
                .into_iter()
                .map(|u| ListItem {
                    app_user_id: u.app_user_id,
                    username: u.username,
                    roles: u.roles,
                    created_at: u.created_at,
                    updated_at: u.updated_at,
                })
                .collect();

            (
                StatusCode::OK,
                Json(ListResponse {
                    status: "success",
                    data,
                    meta: Meta {
                        pagination: Pagination {
                            current_page: r.pagination.current_page,
                            page_size: r.pagination.page_size,
                            total_pages: r.pagination.total_pages,
                            total_items: r.pagination.total_items,
                        },
                    },
                }),
            )
                .into_response()
        }
        Err(e) => {
            let (status, body) = map_error(e);
            tracing::warn!(
                event = "user_list_failure",
                correlation_id = %correlation_id,
                app_user_id = user.app_user_id,
                status = status.as_u16(),
                "List users failure"
            );
            (status, body).into_response()
        }
    }
}

pub async fn details(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: SecuredUser,
    Path(requested_user_id): Path<i64>,
) -> impl IntoResponse {
    let correlation_id = headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.trim().is_empty())
        .map(|v| v.to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    let is_admin_claim = user.is_admin();

    tracing::info!(
        event = "user_details_attempt",
        correlation_id = %correlation_id,
        app_user_id = user.app_user_id,
        username = %user.username,
        requested_user_id,
        path = "/user/{app_user_id}",
        "Get user details attempt"
    );

    let res = user_service::get_user_details(
        &state.db_pool,
        user.app_user_id,
        is_admin_claim,
        requested_user_id,
    )
    .await;

    match res {
        Ok(u) => (
            StatusCode::OK,
            Json(DetailsResponse {
                app_user_id: u.app_user_id,
                username: u.username,
                first_name: u.first_name,
                last_name: u.last_name,
                email: u.email,
                description: u.description,
                profile_url: u.profile_url.unwrap_or_default(),
                roles: u
                    .roles
                    .into_iter()
                    .map(|r| RoleItem {
                        user_role_id: r.user_role_id,
                        name: r.name,
                    })
                    .collect(),
                is_active: u.is_active,
                created_at: u.created_at,
                updated_at: u.updated_at,
            }),
        )
            .into_response(),
        Err(e) => {
            let (status, body) = map_error(e);
            tracing::warn!(
                event = "user_details_failure",
                correlation_id = %correlation_id,
                app_user_id = user.app_user_id,
                status = status.as_u16(),
                "Get user details failure"
            );
            (status, body).into_response()
        }
    }
}

pub async fn suspend(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: SecuredUser,
    Path(target_user_id): Path<i64>,
) -> impl IntoResponse {
    let correlation_id = headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.trim().is_empty())
        .map(|v| v.to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    tracing::info!(
        event = "user_suspend_attempt",
        correlation_id = %correlation_id,
        app_user_id = user.app_user_id,
        username = %user.username,
        target_user_id,
        "Suspend user attempt"
    );

    let res = user_service::suspend_user(&state.db_pool, user.app_user_id, target_user_id).await;

    match res {
        Ok(()) => (
            StatusCode::OK,
            Json(SimpleSuccessResponse {
                status: "success",
                message: "User suspended successfully",
            }),
        )
            .into_response(),
        Err(e) => {
            let (status, body) = map_error(e);
            tracing::warn!(
                event = "user_suspend_failure",
                correlation_id = %correlation_id,
                app_user_id = user.app_user_id,
                status = status.as_u16(),
                "Suspend user failure"
            );
            (status, body).into_response()
        }
    }
}

pub async fn activate(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: SecuredUser,
    Path(target_user_id): Path<i64>,
) -> impl IntoResponse {
    let correlation_id = headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.trim().is_empty())
        .map(|v| v.to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    tracing::info!(
        event = "user_activate_attempt",
        correlation_id = %correlation_id,
        app_user_id = user.app_user_id,
        username = %user.username,
        target_user_id,
        "Activate user attempt"
    );

    let res = user_service::activate_user(&state.db_pool, user.app_user_id, target_user_id).await;

    match res {
        Ok(()) => (
            StatusCode::OK,
            Json(SimpleSuccessResponse {
                status: "success",
                message: "User activated successfully",
            }),
        )
            .into_response(),
        Err(e) => {
            let (status, body) = map_error(e);
            tracing::warn!(
                event = "user_activate_failure",
                correlation_id = %correlation_id,
                app_user_id = user.app_user_id,
                status = status.as_u16(),
                "Activate user failure"
            );
            (status, body).into_response()
        }
    }
}

fn map_error(err: user_service::UserError) -> (StatusCode, Json<ErrorResponse>) {
    match err {
        user_service::UserError::Forbidden => ErrorResponse::forbidden(),
        user_service::UserError::NotFound => ErrorResponse::not_found("User not found"),
        user_service::UserError::Unauthorized => ErrorResponse::unauthorized(),
        user_service::UserError::Validation(m) => ErrorResponse::validation(m),
        user_service::UserError::System => ErrorResponse::system(),
    }
}
