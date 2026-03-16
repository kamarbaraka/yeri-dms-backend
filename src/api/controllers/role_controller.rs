use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};

use crate::{
    api::extractors::secured_user_extractor::SecuredUser,
    domain::errors::api_error::ErrorResponse,
    services::role_service,
    AppState,
};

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
    pub user_role_id: i64,
    pub name: String,
    pub is_active: bool,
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
pub struct DetailsResponse {
    pub user_role_id: i64,
    pub name: String,
    pub description: Option<String>,
    pub is_active: bool,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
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
        event = "role_list_attempt",
        correlation_id = %correlation_id,
        app_user_id = user.app_user_id,
        username = %user.username,
        path = "/role/all",
        "List roles attempt"
    );

    let page = q.page.unwrap_or(1);
    let page_size = q.page_size.unwrap_or(10);

    let res = role_service::list_roles(&state.db_pool, user.app_user_id, page, page_size).await;

    match res {
        Ok(r) => {
            let data = r
                .items
                .into_iter()
                .map(|x| ListItem {
                    user_role_id: x.user_role_id,
                    name: x.name,
                    is_active: x.is_active,
                    created_at: x.created_at,
                    updated_at: x.updated_at,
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
                event = "role_list_failure",
                correlation_id = %correlation_id,
                app_user_id = user.app_user_id,
                status = status.as_u16(),
                "List roles failure"
            );
            (status, body).into_response()
        }
    }
}

pub async fn details(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: SecuredUser,
    Path(user_role_id): Path<i64>,
) -> impl IntoResponse {
    let correlation_id = headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.trim().is_empty())
        .map(|v| v.to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    tracing::info!(
        event = "role_details_attempt",
        correlation_id = %correlation_id,
        app_user_id = user.app_user_id,
        username = %user.username,
        user_role_id,
        path = "/role/{user_role_id}",
        "Get role details attempt"
    );

    let res = role_service::get_role_details(&state.db_pool, user.app_user_id, user_role_id).await;

    match res {
        Ok(r) => (
            StatusCode::OK,
            Json(DetailsResponse {
                user_role_id: r.user_role_id,
                name: r.name,
                description: r.description,
                is_active: r.is_active,
                created_at: r.created_at,
                updated_at: r.updated_at,
            }),
        )
            .into_response(),
        Err(e) => {
            let (status, body) = map_error(e);
            tracing::warn!(
                event = "role_details_failure",
                correlation_id = %correlation_id,
                app_user_id = user.app_user_id,
                status = status.as_u16(),
                "Get role details failure"
            );
            (status, body).into_response()
        }
    }
}

pub async fn suspend(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: SecuredUser,
    Path(user_role_id): Path<i64>,
) -> impl IntoResponse {
    let correlation_id = headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.trim().is_empty())
        .map(|v| v.to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    tracing::info!(
        event = "role_suspend_attempt",
        correlation_id = %correlation_id,
        app_user_id = user.app_user_id,
        username = %user.username,
        user_role_id,
        "Suspend role attempt"
    );

    let res = role_service::suspend_role(&state.db_pool, user.app_user_id, user_role_id).await;

    match res {
        Ok(()) => (
            StatusCode::OK,
            Json(SimpleSuccessResponse {
                status: "success",
                message: "Role suspended successfully",
            }),
        )
            .into_response(),
        Err(e) => {
            let (status, body) = map_error(e);
            tracing::warn!(
                event = "role_suspend_failure",
                correlation_id = %correlation_id,
                app_user_id = user.app_user_id,
                status = status.as_u16(),
                "Suspend role failure"
            );
            (status, body).into_response()
        }
    }
}

pub async fn activate(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: SecuredUser,
    Path(user_role_id): Path<i64>,
) -> impl IntoResponse {
    let correlation_id = headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.trim().is_empty())
        .map(|v| v.to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    tracing::info!(
        event = "role_activate_attempt",
        correlation_id = %correlation_id,
        app_user_id = user.app_user_id,
        username = %user.username,
        user_role_id,
        "Activate role attempt"
    );

    let res = role_service::activate_role(&state.db_pool, user.app_user_id, user_role_id).await;

    match res {
        Ok(()) => (
            StatusCode::OK,
            Json(SimpleSuccessResponse {
                status: "success",
                message: "Role activated successfully",
            }),
        )
            .into_response(),
        Err(e) => {
            let (status, body) = map_error(e);
            tracing::warn!(
                event = "role_activate_failure",
                correlation_id = %correlation_id,
                app_user_id = user.app_user_id,
                status = status.as_u16(),
                "Activate role failure"
            );
            (status, body).into_response()
        }
    }
}

fn map_error(err: role_service::RoleError) -> (StatusCode, Json<ErrorResponse>) {
    match err {
        role_service::RoleError::Forbidden => ErrorResponse::forbidden(),
        role_service::RoleError::NotFound => ErrorResponse::not_found("Role not found"),
        role_service::RoleError::System => ErrorResponse::system(),
    }
}
