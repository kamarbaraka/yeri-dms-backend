use std::time::Instant;

use axum::{
    body::Body,
    extract::MatchedPath,
    http::Request,
    middleware::Next,
    response::Response,
};

use crate::observability::metrics::{HTTP_REQUESTS_TOTAL, HTTP_REQUEST_LATENCY_SECONDS};

pub async fn metrics_middleware(
    matched_path: Option<MatchedPath>,
    request: Request<Body>,
    next: Next,
) -> Response {
    let start = Instant::now();
    let method = request.method().to_string();

    let path = matched_path
        .as_ref()
        .map(|p| p.as_str().to_string())
        .unwrap_or_else(|| "<unknown>".to_string());

    let response = next.run(request).await;
    let status = response.status();
    let elapsed = start.elapsed().as_secs_f64();

    let status_label = status.as_u16().to_string();
    HTTP_REQUESTS_TOTAL
        .with_label_values(&[&method, &path, &status_label])
        .inc();

    HTTP_REQUEST_LATENCY_SECONDS
        .with_label_values(&[&method, &path])
        .observe(elapsed);

    response
}
