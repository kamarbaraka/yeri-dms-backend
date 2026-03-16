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
    services::file_category_service,
    AppState,
};

#[derive(Debug, Deserialize, Validate)]
pub struct CreateFileCategoryRequest {
    #[validate(length(min = 1, max = 60))]
    pub name: String,

    pub description: Option<String>,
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
    pub file_category_id: i64,
    pub name: String,
    pub is_active: bool,
    pub created_at: chrono::DateTime<chrono::Utc>,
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
    pub file_category_id: i64,
    pub name: String,
    pub description: Option<String>,
    pub owner: String,
    pub is_active: bool,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

pub async fn create(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: SecuredUser,
    ValidatedJson(payload): ValidatedJson<CreateFileCategoryRequest>,
) -> impl IntoResponse {
    let correlation_id = headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.trim().is_empty())
        .map(|v| v.to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    tracing::info!(
        event = "file_category_create_attempt",
        correlation_id = %correlation_id,
        app_user_id = user.app_user_id,
        username = %user.username,
        path = "/category/create",
        "Create file category attempt"
    );

    let res = file_category_service::create_file_category(
        &state.db_pool,
        user.app_user_id,
        payload.name.trim(),
        payload.description.as_deref(),
    )
    .await;

    match res {
        Ok(()) => {
            tracing::info!(
                event = "file_category_create_success",
                correlation_id = %correlation_id,
                app_user_id = user.app_user_id,
                "Create file category success"
            );
            (
                StatusCode::CREATED,
                Json(SimpleSuccessResponse {
                    status: "success",
                    message: "File category created successfully",
                }),
            )
                .into_response()
        }
        Err(e) => {
            let error_dbg = format!("{e:?}");
            let (status, body) = map_error(e);
            tracing::warn!(
                event = "file_category_create_failure",
                correlation_id = %correlation_id,
                app_user_id = user.app_user_id,
                status = status.as_u16(),
                error = %error_dbg,
                "Create file category failure"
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

    let page = q.page.unwrap_or(1);
    let page_size = q.page_size.unwrap_or(10);
    let is_admin = user.is_admin();

    tracing::info!(
        event = "file_category_list_attempt",
        correlation_id = %correlation_id,
        app_user_id = user.app_user_id,
        username = %user.username,
        is_admin,
        path = "/category/all",
        "List file categories attempt"
    );

    let res = file_category_service::list_file_categories(
        &state.db_pool,
        user.app_user_id,
        is_admin,
        page,
        page_size,
    )
    .await;

    match res {
        Ok(r) => {
            let data = r
                .items
                .into_iter()
                .map(|i| ListItem {
                    file_category_id: i.file_category_id,
                    name: i.name,
                    is_active: i.is_active,
                    created_at: i.created_at,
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
                event = "file_category_list_failure",
                correlation_id = %correlation_id,
                app_user_id = user.app_user_id,
                status = status.as_u16(),
                "List file categories failure"
            );
            (status, body).into_response()
        }
    }
}

pub async fn details(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: SecuredUser,
    Path(file_category_id): Path<i64>,
) -> impl IntoResponse {
    let correlation_id = headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.trim().is_empty())
        .map(|v| v.to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    let is_admin = user.is_admin();

    tracing::info!(
        event = "file_category_details_attempt",
        correlation_id = %correlation_id,
        app_user_id = user.app_user_id,
        username = %user.username,
        is_admin,
        file_category_id,
        path = "/category/{file_category_id}",
        "Get file category details attempt"
    );

    let res = file_category_service::get_file_category_details(
        &state.db_pool,
        user.app_user_id,
        is_admin,
        file_category_id,
    )
    .await;

    match res {
        Ok(fc) => (
            StatusCode::OK,
            Json(DetailsResponse {
                file_category_id: fc.file_category_id,
                name: fc.name,
                description: fc.description,
                owner: fc.owner,
                is_active: fc.is_active,
                created_at: fc.created_at,
                updated_at: fc.updated_at,
            }),
        )
            .into_response(),
        Err(e) => {
            let (status, body) = map_error(e);
            tracing::warn!(
                event = "file_category_details_failure",
                correlation_id = %correlation_id,
                app_user_id = user.app_user_id,
                status = status.as_u16(),
                "Get file category details failure"
            );
            (status, body).into_response()
        }
    }
}

pub async fn suspend(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: SecuredUser,
    Path(file_category_id): Path<i64>,
) -> impl IntoResponse {
    let correlation_id = headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.trim().is_empty())
        .map(|v| v.to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    let is_admin = user.is_admin();

    tracing::info!(
        event = "file_category_suspend_attempt",
        correlation_id = %correlation_id,
        app_user_id = user.app_user_id,
        username = %user.username,
        is_admin,
        file_category_id,
        "Suspend file category attempt"
    );

    let res = file_category_service::suspend_file_category(
        &state.db_pool,
        user.app_user_id,
        is_admin,
        file_category_id,
    )
    .await;

    match res {
        Ok(()) => (
            StatusCode::OK,
            Json(SimpleSuccessResponse {
                status: "success",
                message: "File category suspended",
            }),
        )
            .into_response(),
        Err(e) => {
            let (status, body) = map_error(e);
            tracing::warn!(
                event = "file_category_suspend_failure",
                correlation_id = %correlation_id,
                app_user_id = user.app_user_id,
                status = status.as_u16(),
                "Suspend file category failure"
            );
            (status, body).into_response()
        }
    }
}

pub async fn activate(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: SecuredUser,
    Path(file_category_id): Path<i64>,
) -> impl IntoResponse {
    let correlation_id = headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.trim().is_empty())
        .map(|v| v.to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    let is_admin = user.is_admin();

    tracing::info!(
        event = "file_category_activate_attempt",
        correlation_id = %correlation_id,
        app_user_id = user.app_user_id,
        username = %user.username,
        is_admin,
        file_category_id,
        "Activate file category attempt"
    );

    let res = file_category_service::activate_file_category(
        &state.db_pool,
        user.app_user_id,
        is_admin,
        file_category_id,
    )
    .await;

    match res {
        Ok(()) => (
            StatusCode::OK,
            Json(SimpleSuccessResponse {
                status: "success",
                message: "File category activated",
            }),
        )
            .into_response(),
        Err(e) => {
            let (status, body) = map_error(e);
            tracing::warn!(
                event = "file_category_activate_failure",
                correlation_id = %correlation_id,
                app_user_id = user.app_user_id,
                status = status.as_u16(),
                "Activate file category failure"
            );
            (status, body).into_response()
        }
    }
}

fn map_error(err: file_category_service::FileCategoryError) -> (StatusCode, Json<ErrorResponse>) {
    match err {
        file_category_service::FileCategoryError::CategoryExists => {
            ErrorResponse::category_exists()
        }
        file_category_service::FileCategoryError::Forbidden => ErrorResponse::forbidden(),
        file_category_service::FileCategoryError::NotFound => {
            ErrorResponse::validation("File category not found")
        }
        file_category_service::FileCategoryError::InvalidState => {
            ErrorResponse::validation("Invalid file category state")
        }
        file_category_service::FileCategoryError::System => ErrorResponse::system(),
    }
}
