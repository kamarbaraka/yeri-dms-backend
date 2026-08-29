use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;

use crate::{
    observability::metrics,
    AppState,
};

pub async fn health() -> impl IntoResponse {
    Json(json!({"status": "UP"}))
}

pub async fn ready(State(state): State<AppState>) -> Response {
    metrics::DB_POOL_CONNECTIONS.set(state.db_pool.size() as i64);

    let db_ok = sqlx::query("SELECT 1")
        .execute(&state.db_pool)
        .await
        .is_ok();

    if db_ok {
        (StatusCode::OK, Json(json!({"status": "READY"}))).into_response()
    } else {
        (StatusCode::SERVICE_UNAVAILABLE, Json(json!({"status": "NOT_READY"}))).into_response()
    }
}

pub async fn metrics_endpoint() -> Response {
    match metrics::gather_metrics_text() {
        Ok(body) => (StatusCode::OK, body).into_response(),
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, "metrics unavailable".to_string()).into_response(),
    }
}
