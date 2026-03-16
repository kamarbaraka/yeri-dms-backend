use axum::{
    extract::{Multipart, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use futures_util::TryStreamExt;
use http_body::Frame;
use http_body_util::StreamBody;
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use tokio_util::io::ReaderStream;

use crate::{
    api::extractors::secured_user_extractor::SecuredUser,
    domain::errors::api_error::ErrorResponse,
    services::file_store_service,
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
    pub file_store_id: i64,
    pub group: String,
    pub category: Option<String>,
    pub tags: Option<String>,
    pub name: String,
    pub r#type: String,
    pub owner: String,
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
    pub file_store_id: i64,
    pub name: String,
    pub r#type: String,
    pub size: i64,
    pub description: Option<String>,
    pub group: String,
    pub owner: String,
    pub category: Option<String>,
    pub tags: Option<String>,
    pub url: String,
    pub file_access_token: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

pub async fn upload(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: SecuredUser,
    mut multipart: Multipart,
) -> impl IntoResponse {
    let correlation_id = headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.trim().is_empty())
        .map(|v| v.to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    tracing::info!(
        event = "file_upload_attempt",
        correlation_id = %correlation_id,
        app_user_id = user.app_user_id,
        username = %user.username,
        path = "/file/upload",
        "Upload file attempt"
    );

    let mut file_name: Option<String> = None;
    let mut description: Option<String> = None;
    let mut tags: Option<String> = None;
    let mut file_group_id: Option<i64> = None;
    let mut file_category_id: Option<i64> = None;
    let mut file_part: Option<reqwest::multipart::Part> = None;
    let mut temp_file_path: Option<std::path::PathBuf> = None;

    loop {
        let field = match multipart.next_field().await {
            Ok(Some(f)) => f,
            Ok(None) => break,
            Err(_) => return ErrorResponse::validation("Invalid request payload").into_response(),
        };

        let name = field.name().unwrap_or("");

        match name {
            "file_name" => {
                let v = match field.text().await {
                    Ok(v) => v.trim().to_string(),
                    Err(_) => return ErrorResponse::validation("Invalid request payload").into_response(),
                };
                if !v.is_empty() {
                    file_name = Some(v);
                }
            }
            "description" => {
                let v = match field.text().await {
                    Ok(v) => v.trim().to_string(),
                    Err(_) => return ErrorResponse::validation("Invalid request payload").into_response(),
                };
                if !v.is_empty() {
                    description = Some(v);
                }
            }
            "tags" => {
                let v = match field.text().await {
                    Ok(v) => v.trim().to_string(),
                    Err(_) => return ErrorResponse::validation("Invalid request payload").into_response(),
                };
                if !v.is_empty() {
                    tags = Some(v);
                }
            }
            "file_group_id" => {
                let v = match field.text().await {
                    Ok(v) => v,
                    Err(_) => return ErrorResponse::validation("Invalid request payload").into_response(),
                };
                if let Ok(id) = v.trim().parse::<i64>() {
                    file_group_id = Some(id);
                }
            }
            "file_category_id" => {
                let v = match field.text().await {
                    Ok(v) => v,
                    Err(_) => return ErrorResponse::validation("Invalid request payload").into_response(),
                };
                let v = v.trim();
                if !v.is_empty() {
                    if let Ok(id) = v.parse::<i64>() {
                        file_category_id = Some(id);
                    }
                }
            }
            "file" => {
                let filename = field
                    .file_name()
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "upload.bin".to_string());

                let path = std::env::temp_dir().join(format!(
                    "brisk_dms_upload_{}",
                    uuid::Uuid::new_v4()
                ));

                let mut out = match tokio::fs::File::create(&path).await {
                    Ok(f) => f,
                    Err(_) => return ErrorResponse::system().into_response(),
                };

                let mut field = field;
                loop {
                    let chunk = match field.chunk().await {
                        Ok(v) => v,
                        Err(_) => return ErrorResponse::validation("Invalid request payload").into_response(),
                    };

                    let Some(chunk) = chunk else { break; };

                    if out.write_all(&chunk).await.is_err() {
                        return ErrorResponse::system().into_response();
                    }
                }

                if out.flush().await.is_err() {
                    return ErrorResponse::system().into_response();
                }

                let file = match tokio::fs::File::open(&path).await {
                    Ok(f) => f,
                    Err(_) => return ErrorResponse::system().into_response(),
                };

                let stream = ReaderStream::new(file)
                    .map_ok(Frame::data)
                    .map_err(|e| -> Box<dyn std::error::Error + Send + Sync> { Box::new(e) });

                let body = reqwest::Body::wrap(StreamBody::new(stream));

                file_part = Some(
                    reqwest::multipart::Part::stream(body)
                        .file_name(filename)
                        .mime_str("application/octet-stream")
                        .unwrap(),
                );
                temp_file_path = Some(path);
            }
            _ => {}
        }
    }

    let Some(file_name) = file_name else {
        return ErrorResponse::validation("Invalid request payload").into_response();
    };
    let Some(file_group_id) = file_group_id else {
        return ErrorResponse::validation("Invalid request payload").into_response();
    };
    let Some(file_part) = file_part else {
        return ErrorResponse::validation("Invalid request payload").into_response();
    };

    let is_admin = user.is_admin();

    let res = file_store_service::upload_file(
        &state.config,
        &state.db_pool,
        state.alfresco_http_client.clone(),
        user.app_user_id,
        is_admin,
        file_name.trim(),
        description.as_deref(),
        tags.as_deref(),
        file_group_id,
        file_category_id,
        file_part,
    )
    .await;

    if let Some(p) = temp_file_path {
        let _ = tokio::fs::remove_file(p).await;
    }

    match res {
        Ok(()) => (
            StatusCode::CREATED,
            Json(SimpleSuccessResponse {
                status: "success",
                message: "File uploaded successfully",
            }),
        )
            .into_response(),
        Err(e) => {
            let error_dbg = format!("{e:?}");
            let (status, body) = map_error(e);
            tracing::warn!(
                event = "file_upload_failure",
                correlation_id = %correlation_id,
                app_user_id = user.app_user_id,
                status = status.as_u16(),
                error = %error_dbg,
                "Upload file failure"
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
        event = "file_list_attempt",
        correlation_id = %correlation_id,
        app_user_id = user.app_user_id,
        username = %user.username,
        is_admin,
        path = "/file/all",
        "List files attempt"
    );

    let res = file_store_service::list_files(&state.db_pool, user.app_user_id, is_admin, page, page_size).await;

    match res {
        Ok(r) => {
            let data = r
                .items
                .into_iter()
                .map(|i| ListItem {
                    file_store_id: i.file_store_id,
                    group: i.group,
                    category: i.category,
                    tags: i.tags,
                    name: i.name,
                    r#type: i.file_type,
                    owner: i.owner,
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
                event = "file_list_failure",
                correlation_id = %correlation_id,
                app_user_id = user.app_user_id,
                status = status.as_u16(),
                "List files failure"
            );
            (status, body).into_response()
        }
    }
}

pub async fn details(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: SecuredUser,
    Path(file_store_id): Path<i64>,
) -> impl IntoResponse {
    let correlation_id = headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.trim().is_empty())
        .map(|v| v.to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    let is_admin = user.is_admin();

    tracing::info!(
        event = "file_details_attempt",
        correlation_id = %correlation_id,
        app_user_id = user.app_user_id,
        username = %user.username,
        is_admin,
        file_store_id,
        path = "/file/{file_store_id}",
        "Get file details attempt"
    );

    let res = file_store_service::get_file_details(
        &state.config,
        &state.db_pool,
        user.app_user_id,
        is_admin,
        file_store_id,
    )
    .await;

    match res {
        Ok(r) => (
            StatusCode::OK,
            Json(DetailsResponse {
                file_store_id: r.file.file_store_id,
                name: r.file.name,
                r#type: r.file.file_type,
                size: r.file.file_size,
                description: r.file.description,
                group: r.file.group,
                owner: r.file.owner,
                category: r.file.category,
                tags: r.file.tags,
                url: r.file.file_url,
                file_access_token: r.file_access_token,
                created_at: r.file.created_at,
                updated_at: r.file.updated_at,
            }),
        )
            .into_response(),
        Err(e) => {
            let (status, body) = map_error(e);
            tracing::warn!(
                event = "file_details_failure",
                correlation_id = %correlation_id,
                app_user_id = user.app_user_id,
                status = status.as_u16(),
                "Get file details failure"
            );
            (status, body).into_response()
        }
    }
}

pub async fn delete(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: SecuredUser,
    Path(file_store_id): Path<i64>,
) -> impl IntoResponse {
    let correlation_id = headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.trim().is_empty())
        .map(|v| v.to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    let is_admin = user.is_admin();

    tracing::info!(
        event = "file_delete_attempt",
        correlation_id = %correlation_id,
        app_user_id = user.app_user_id,
        username = %user.username,
        is_admin,
        file_store_id,
        "Delete file attempt"
    );

    let res = file_store_service::delete_file(&state.db_pool, user.app_user_id, is_admin, file_store_id).await;

    match res {
        Ok(()) => (
            StatusCode::OK,
            Json(SimpleSuccessResponse {
                status: "success",
                message: "File deleted successfully",
            }),
        )
            .into_response(),
        Err(e) => {
            let (status, body) = map_error(e);
            tracing::warn!(
                event = "file_delete_failure",
                correlation_id = %correlation_id,
                app_user_id = user.app_user_id,
                status = status.as_u16(),
                "Delete file failure"
            );
            (status, body).into_response()
        }
    }
}

fn map_error(err: file_store_service::FileStoreError) -> (StatusCode, Json<ErrorResponse>) {
    match err {
        file_store_service::FileStoreError::FileExists => ErrorResponse::file_exists(),
        file_store_service::FileStoreError::Forbidden => ErrorResponse::forbidden(),
        file_store_service::FileStoreError::NotFound => ErrorResponse::validation("File not found"),
        file_store_service::FileStoreError::InvalidState => {
            ErrorResponse::validation("Invalid file state")
        }
        file_store_service::FileStoreError::Unauthorized => ErrorResponse::unauthorized(),
        file_store_service::FileStoreError::System => ErrorResponse::system(),
    }
}
