use std::time::Duration;

use once_cell::sync::Lazy;
use prometheus::{Encoder, HistogramOpts, HistogramVec, IntCounterVec, IntGauge, Opts, Registry, TextEncoder};

pub static REGISTRY: Lazy<Registry> = Lazy::new(Registry::new);

pub static HTTP_REQUESTS_TOTAL: Lazy<IntCounterVec> = Lazy::new(|| {
    let c = IntCounterVec::new(
        Opts::new("http_requests_total", "Total number of HTTP requests"),
        &["method", "path", "status"],
    )
    .expect("http_requests_total");
    REGISTRY
        .register(Box::new(c.clone()))
        .expect("register http_requests_total");
    c
});

pub static HTTP_REQUEST_LATENCY_SECONDS: Lazy<HistogramVec> = Lazy::new(|| {
    let h = HistogramVec::new(
        HistogramOpts::new(
            "http_request_latency_seconds",
            "HTTP request latency in seconds",
        ),
        &["method", "path"],
    )
    .expect("http_request_latency_seconds");
    REGISTRY
        .register(Box::new(h.clone()))
        .expect("register http_request_latency_seconds");
    h
});

pub static ALFRESCO_REQUEST_LATENCY_SECONDS: Lazy<HistogramVec> = Lazy::new(|| {
    let h = HistogramVec::new(
        HistogramOpts::new(
            "alfresco_request_latency_seconds",
            "Alfresco request latency in seconds",
        ),
        &["endpoint"],
    )
    .expect("alfresco_request_latency_seconds");
    REGISTRY
        .register(Box::new(h.clone()))
        .expect("register alfresco_request_latency_seconds");
    h
});

pub static DB_POOL_CONNECTIONS: Lazy<IntGauge> = Lazy::new(|| {
    let g = IntGauge::with_opts(Opts::new(
        "db_pool_connections",
        "Number of connections in the DB pool",
    ))
    .expect("db_pool_connections");
    REGISTRY
        .register(Box::new(g.clone()))
        .expect("register db_pool_connections");
    g
});

pub fn observe_alfresco_latency(endpoint: &str, duration: Duration) {
    ALFRESCO_REQUEST_LATENCY_SECONDS
        .with_label_values(&[endpoint])
        .observe(duration.as_secs_f64());
}

pub fn gather_metrics_text() -> Result<String, String> {
    let mf = REGISTRY.gather();
    let encoder = TextEncoder::new();
    let mut buffer = Vec::new();
    encoder
        .encode(&mf, &mut buffer)
        .map_err(|e| e.to_string())?;

    String::from_utf8(buffer).map_err(|e| e.to_string())
}
