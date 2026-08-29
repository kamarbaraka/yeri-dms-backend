use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    response::Response,
    Json,
};
use meilisearch_sdk::errors::Error as MeilisearchError;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    api::extractors::secured_user_extractor::SecuredUser,
    domain::errors::api_error::ErrorResponse,
    AppState,
};

#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    pub q: Option<String>,
    pub page: Option<i64>,
    pub size: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct SearchResponse {
    pub status: &'static str,
    pub data: Vec<Value>,
    pub meta: Meta,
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

pub async fn file_search(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: SecuredUser,
    Query(q): Query<SearchQuery>,
) -> impl IntoResponse {
    search_index(state, headers, user, "files", q, Some("app_user_id")).await
}

pub async fn folder_search(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: SecuredUser,
    Query(q): Query<SearchQuery>,
) -> impl IntoResponse {
    search_index(state, headers, user, "folders", q, Some("app_user_id")).await
}

pub async fn category_search(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: SecuredUser,
    Query(q): Query<SearchQuery>,
) -> impl IntoResponse {
    search_index(state, headers, user, "categories", q, Some("app_user_id")).await
}

pub async fn user_search(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: SecuredUser,
    Query(q): Query<SearchQuery>,
) -> impl IntoResponse {
    search_index(state, headers, user, "users", q, None).await
}

async fn search_index(
    state: AppState,
    headers: HeaderMap,
    user: SecuredUser,
    index_name: &str,
    q: SearchQuery,
    owner_field: Option<&str>,
) -> Response {
    let correlation_id = headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.trim().is_empty())
        .map(|v| v.to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    let Some(query) = q.q.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) else {
        return ErrorResponse::validation("Query parameter q is required")
            .into_response();
    };

    let page = q.page.unwrap_or(1).max(1);
    let page_size = q.size.unwrap_or(10).max(1).min(100);
    let offset = (page - 1) * page_size;

    let is_admin = user.is_admin();

    let mut filters: Vec<String> = Vec::new();
    if !is_admin {
        filters.push("is_active = true".to_string());
        if let Some(owner_field) = owner_field {
            filters.push(format!("{owner_field} = {}", user.app_user_id));
        }
    } else {
        filters.push("is_active = true".to_string());
    }

    let filter_str = if filters.is_empty() {
        None
    } else {
        Some(filters.join(" AND "))
    };

    let t0 = std::time::Instant::now();

    let index = state.meilisearch.index(index_name);
    let mut search = index.search();
    search.with_query(&query);
    search.with_offset(offset as usize);
    search.with_limit(page_size as usize);
    if let Some(f) = filter_str.as_deref() {
        search.with_filter(f);
    }

    let res = search.execute::<Value>().await;

    let duration_ms = t0.elapsed().as_millis() as u64;

    match res {
        Ok(r) => {
            let total_items = r.estimated_total_hits.unwrap_or(0) as i64;
            let total_pages = ((total_items + page_size - 1) / page_size).max(1);

            tracing::info!(
                event = "meilisearch_search_success",
                correlation_id = %correlation_id,
                index = index_name,
                page,
                page_size,
                total_items,
                duration_ms,
                "Search succeeded"
            );

            (
                StatusCode::OK,
                Json(SearchResponse {
                    status: "success",
                    data: r.hits.into_iter().map(|h| h.result).collect(),
                    meta: Meta {
                        pagination: Pagination {
                            current_page: page,
                            page_size,
                            total_pages,
                            total_items,
                        },
                    },
                }),
            )
                .into_response()
        }
        Err(e) => {
            log_meili_error(&correlation_id, index_name, duration_ms, &e);
            ErrorResponse::system().into_response()
        }
    }
}

fn log_meili_error(correlation_id: &str, index_name: &str, duration_ms: u64, e: &MeilisearchError) {
    tracing::error!(
        event = "meilisearch_search_failure",
        correlation_id = %correlation_id,
        index = index_name,
        duration_ms,
        error = %e,
        "Search failed"
    );
}
