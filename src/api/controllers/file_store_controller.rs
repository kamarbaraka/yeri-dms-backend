use axum::{
    extract::{Multipart, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    response::Response,
    Json,
};
use std::path::PathBuf;
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use tokio_util::io::ReaderStream;

use crate::{
    api::extractors::secured_user_extractor::SecuredUser,
    domain::errors::api_error::ErrorResponse,
    services::file_store_service,
    services::meilisearch_indexer,
    AppState,
};

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

pub async fn download(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(path): Path<String>,
) -> Response {
    let rel = path.trim_start_matches('/');
    if rel.is_empty() || rel.contains("..") {
        return ErrorResponse::validation("Invalid path").into_response();
    }

    if rel.contains('\\') {
        return ErrorResponse::validation("Invalid path").into_response();
    }

    let full_path: PathBuf = state.config.dms.root_dir.join(rel);
    let root = match tokio::fs::canonicalize(&state.config.dms.root_dir).await {
        Ok(p) => p,
        Err(_) => return ErrorResponse::system().into_response(),
    };
    let canon = match tokio::fs::canonicalize(&full_path).await {
        Ok(p) => p,
        Err(_) => return ErrorResponse::validation("File not found").into_response(),
    };

    if !canon.starts_with(&root) {
        return ErrorResponse::validation("Invalid path").into_response();
    }

    let md = match tokio::fs::metadata(&canon).await {
        Ok(m) => m,
        Err(_) => return ErrorResponse::validation("File not found").into_response(),
    };

    if !md.is_file() {
        return ErrorResponse::validation("File not found").into_response();
    }

    let size = md.len();
    let range = headers
        .get(axum::http::header::RANGE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());

    let mut file = match tokio::fs::File::open(&canon).await {
        Ok(f) => f,
        Err(_) => return ErrorResponse::validation("File not found").into_response(),
    };

    let (status, start, end) = match range.as_deref() {
        Some(r) if r.starts_with("bytes=") => {
            let r = &r[6..];
            let parts: Vec<&str> = r.split('-').collect();
            if parts.len() != 2 {
                return ErrorResponse::validation("Invalid Range").into_response();
            }

            let start_opt = if parts[0].trim().is_empty() {
                None
            } else {
                parts[0].trim().parse::<u64>().ok()
            };
            let end_opt = if parts[1].trim().is_empty() {
                None
            } else {
                parts[1].trim().parse::<u64>().ok()
            };

            let (start, end) = match (start_opt, end_opt) {
                (Some(s), Some(e)) if s <= e && e < size => (s, e),
                (Some(s), None) if s < size => (s, size.saturating_sub(1)),
                (None, Some(suffix)) if suffix > 0 => {
                    let suffix = suffix.min(size);
                    (size - suffix, size.saturating_sub(1))
                }
                _ => {
                    return ErrorResponse::validation("Invalid Range").into_response();
                }
            };

            (StatusCode::PARTIAL_CONTENT, start, end)
        }
        _ => (StatusCode::OK, 0, size.saturating_sub(1)),
    };

    let len = end.saturating_sub(start).saturating_add(1);

    if start > 0 {
        if tokio::io::AsyncSeekExt::seek(&mut file, std::io::SeekFrom::Start(start))
            .await
            .is_err()
        {
            return ErrorResponse::system().into_response();
        }
    }

    let limited = tokio::io::AsyncReadExt::take(file, len);
    let stream = ReaderStream::new(limited);
    let body = axum::body::Body::from_stream(stream);

    let mut resp = Response::new(body);
    *resp.status_mut() = status;
    let headers_mut = resp.headers_mut();
    headers_mut.insert(axum::http::header::ACCEPT_RANGES, axum::http::HeaderValue::from_static("bytes"));
    headers_mut.insert(axum::http::header::CONTENT_TYPE, axum::http::HeaderValue::from_static("application/octet-stream"));
    headers_mut.insert(
        axum::http::header::CONTENT_LENGTH,
        axum::http::HeaderValue::from_str(&len.to_string()).unwrap(),
    );
    if status == StatusCode::PARTIAL_CONTENT {
        let cr = format!("bytes {}-{}/{}", start, end, size);
        if let Ok(v) = axum::http::HeaderValue::from_str(&cr) {
            headers_mut.insert(axum::http::header::CONTENT_RANGE, v);
        }
    }

    resp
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

                let _ = filename;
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
    let Some(temp_file_path) = temp_file_path else {
        return ErrorResponse::validation("Invalid request payload").into_response();
    };

    let is_admin = user.is_admin();

    let res = file_store_service::upload_file(
        &state.config,
        &state.db_pool,
        user.app_user_id,
        is_admin,
        file_name.trim(),
        description.as_deref(),
        tags.as_deref(),
        file_group_id,
        file_category_id,
        &temp_file_path,
    )
    .await;

    let _ = tokio::fs::remove_file(temp_file_path).await;

    match res {
        Ok(file_store_id) => {
            let details = file_store_service::get_file_details(
                &state.config,
                &state.db_pool,
                user.app_user_id,
                is_admin,
                file_store_id,
            )
            .await;

            if let Err(e) = meilisearch_indexer::upsert_file_by_id(&state.db_pool, &state.meilisearch, file_store_id).await {
                tracing::error!(
                    event = "meilisearch_file_upsert_failed",
                    file_store_id,
                    error = %e,
                    "Meilisearch file upsert failed"
                );
            }

            match details {
                Ok(r) => {
                    let base = format!("{}/file-store", state.config.dms_base_url().trim_end_matches('/'));
                    let url = if r.file_url.trim().is_empty() {
                        r.file_url
                    } else {
                        format!(
                            "{}/{}",
                            base.trim_end_matches('/'),
                            r.file_url.trim_start_matches('/')
                        )
                    };

                    (
                        StatusCode::CREATED,
                        Json(DetailsResponse {
                            file_store_id: r.file_store_id,
                            name: r.name,
                            r#type: r.file_type,
                            size: r.file_size,
                            description: r.description,
                            group: r.group,
                            owner: r.owner,
                            category: r.category,
                            tags: r.tags,
                            url,
                            created_at: r.created_at,
                            updated_at: r.updated_at,
                        }),
                    )
                        .into_response()
                }
                Err(e) => {
                    let (status, body) = map_error(e);
                    (status, body).into_response()
                }
            }
        }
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
        Ok(r) => {
            let base = format!("{}/file-store", state.config.dms_base_url().trim_end_matches('/'));
            let url = if r.file_url.trim().is_empty() {
                r.file_url
            } else {
                format!(
                    "{}/{}",
                    base.trim_end_matches('/'),
                    r.file_url.trim_start_matches('/')
                )
            };

            (
            StatusCode::OK,
            Json(DetailsResponse {
                file_store_id: r.file_store_id,
                name: r.name,
                r#type: r.file_type,
                size: r.file_size,
                description: r.description,
                group: r.group,
                owner: r.owner,
                category: r.category,
                tags: r.tags,
                url,
                created_at: r.created_at,
                updated_at: r.updated_at,
            }),
        )
            .into_response()
        }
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
        file_store_service::FileStoreError::InvalidFileName => {
            ErrorResponse::validation("Invalid file name")
        }
        file_store_service::FileStoreError::System => ErrorResponse::system(),
    }
}
