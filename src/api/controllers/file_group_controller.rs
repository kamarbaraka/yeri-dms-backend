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
    services::file_group_service,
    AppState,
};

#[derive(Debug, Deserialize, Validate)]
pub struct CreateFileGroupRequest {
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
    pub file_group_id: i64,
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
    pub file_group_id: i64,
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
    ValidatedJson(payload): ValidatedJson<CreateFileGroupRequest>,
) -> impl IntoResponse {
    let correlation_id = headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.trim().is_empty())
        .map(|v| v.to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    tracing::info!(
        event = "file_group_create_attempt",
        correlation_id = %correlation_id,
        app_user_id = user.app_user_id,
        username = %user.username,
        path = "/group/create",
        "Create file group attempt"
    );

    let res = file_group_service::create_file_group(
        &state.config,
        &state.db_pool,
        state.alfresco_http_client.clone(),
        user.app_user_id,
        payload.name.trim(),
        payload.description.as_deref(),
    )
    .await;

    match res {
        Ok(()) => {
            tracing::info!(
                event = "file_group_create_success",
                correlation_id = %correlation_id,
                app_user_id = user.app_user_id,
                "Create file group success"
            );
            (
                StatusCode::CREATED,
                Json(SimpleSuccessResponse {
                    status: "success",
                    message: "File group created successfully",
                }),
            )
                .into_response()
        }
        Err(e) => {
            let error_dbg = format!("{e:?}");
            let (status, body) = map_error(e);
            tracing::warn!(
                event = "file_group_create_failure",
                correlation_id = %correlation_id,
                app_user_id = user.app_user_id,
                status = status.as_u16(),
                error = %error_dbg,
                "Create file group failure"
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
        event = "file_group_list_attempt",
        correlation_id = %correlation_id,
        app_user_id = user.app_user_id,
        username = %user.username,
        is_admin,
        path = "/group/all",
        "List file groups attempt"
    );

    let res = file_group_service::list_file_groups(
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
                    file_group_id: i.file_group_id,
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
                event = "file_group_list_failure",
                correlation_id = %correlation_id,
                app_user_id = user.app_user_id,
                status = status.as_u16(),
                "List file groups failure"
            );
            (status, body).into_response()
        }
    }
}

pub async fn details(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: SecuredUser,
    Path(file_group_id): Path<i64>,
) -> impl IntoResponse {
    let correlation_id = headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.trim().is_empty())
        .map(|v| v.to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    let is_admin = user.is_admin();

    tracing::info!(
        event = "file_group_details_attempt",
        correlation_id = %correlation_id,
        app_user_id = user.app_user_id,
        username = %user.username,
        is_admin,
        file_group_id,
        path = "/group/{file_group_id}",
        "Get file group details attempt"
    );

    let res = file_group_service::get_file_group_details(
        &state.db_pool,
        user.app_user_id,
        is_admin,
        file_group_id,
    )
    .await;

    match res {
        Ok(fg) => (
            StatusCode::OK,
            Json(DetailsResponse {
                file_group_id: fg.file_group_id,
                name: fg.name,
                description: fg.description,
                owner: fg.owner,
                is_active: fg.is_active,
                created_at: fg.created_at,
                updated_at: fg.updated_at,
            }),
        )
            .into_response(),
        Err(e) => {
            let (status, body) = map_error(e);
            tracing::warn!(
                event = "file_group_details_failure",
                correlation_id = %correlation_id,
                app_user_id = user.app_user_id,
                status = status.as_u16(),
                "Get file group details failure"
            );
            (status, body).into_response()
        }
    }
}

pub async fn suspend(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: SecuredUser,
    Path(file_group_id): Path<i64>,
) -> impl IntoResponse {
    let correlation_id = headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.trim().is_empty())
        .map(|v| v.to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    let is_admin = user.is_admin();

    tracing::info!(
        event = "file_group_suspend_attempt",
        correlation_id = %correlation_id,
        app_user_id = user.app_user_id,
        username = %user.username,
        is_admin,
        file_group_id,
        "Suspend file group attempt"
    );

    let res = file_group_service::suspend_file_group(
        &state.db_pool,
        user.app_user_id,
        is_admin,
        file_group_id,
    )
    .await;

    match res {
        Ok(()) => (
            StatusCode::OK,
            Json(SimpleSuccessResponse {
                status: "success",
                message: "File group suspended",
            }),
        )
            .into_response(),
        Err(e) => {
            let (status, body) = map_error(e);
            tracing::warn!(
                event = "file_group_suspend_failure",
                correlation_id = %correlation_id,
                app_user_id = user.app_user_id,
                status = status.as_u16(),
                "Suspend file group failure"
            );
            (status, body).into_response()
        }
    }
}

pub async fn activate(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: SecuredUser,
    Path(file_group_id): Path<i64>,
) -> impl IntoResponse {
    let correlation_id = headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.trim().is_empty())
        .map(|v| v.to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    let is_admin = user.is_admin();

    tracing::info!(
        event = "file_group_activate_attempt",
        correlation_id = %correlation_id,
        app_user_id = user.app_user_id,
        username = %user.username,
        is_admin,
        file_group_id,
        "Activate file group attempt"
    );

    let res = file_group_service::activate_file_group(
        &state.db_pool,
        user.app_user_id,
        is_admin,
        file_group_id,
    )
    .await;

    match res {
        Ok(()) => (
            StatusCode::OK,
            Json(SimpleSuccessResponse {
                status: "success",
                message: "File group activated",
            }),
        )
            .into_response(),
        Err(e) => {
            let (status, body) = map_error(e);
            tracing::warn!(
                event = "file_group_activate_failure",
                correlation_id = %correlation_id,
                app_user_id = user.app_user_id,
                status = status.as_u16(),
                "Activate file group failure"
            );
            (status, body).into_response()
        }
    }
}

fn map_error(err: file_group_service::FileGroupError) -> (StatusCode, Json<ErrorResponse>) {
    match err {
        file_group_service::FileGroupError::FileGroupExists => ErrorResponse::file_group_exists(),
        file_group_service::FileGroupError::Forbidden => ErrorResponse::forbidden(),
        file_group_service::FileGroupError::NotFound => ErrorResponse::validation("File group not found"),
        file_group_service::FileGroupError::InvalidState => ErrorResponse::validation("Invalid file group state"),
        file_group_service::FileGroupError::Unauthorized => ErrorResponse::unauthorized(),
        file_group_service::FileGroupError::System => ErrorResponse::system(),
    }
}
