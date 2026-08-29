use std::net::SocketAddr;

use axum::Router;
use sqlx::PgPool;
use tokio::signal;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

mod api;
mod config;
mod domain;
mod infrastructure;
mod integrations;
mod observability;
mod repositories;
mod services;
mod startup;

use config::app_config::AppConfig;
use meilisearch_sdk::client::Client as MeilisearchClient;
use moka::future::Cache;
use services::meilisearch_indexer;

#[derive(Clone)]
pub struct AppState {
    pub config: AppConfig,
    pub db_pool: PgPool,
    pub meilisearch: MeilisearchClient,
    pub session_cache: Cache<String, crate::repositories::session_repository::ActiveSession>,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .with(tracing_subscriber::fmt::layer().json())
        .init();

    let initialized = match startup::initializer::initialize().await {
        Ok(a) => a,
        Err(e) => {
            tracing::error!(error = %e, "Startup initialization failed");
            std::process::exit(1);
        }
    };

    let meilisearch_master_key = initialized.config.meilisearch_master_key.trim().to_string();

    let meilisearch_base_url = initialized.config.meilisearch_base_url();

    let state = AppState {
        config: initialized.config,
        db_pool: initialized.db_pool,
        meilisearch: MeilisearchClient::new(
            meilisearch_base_url,
            Some(meilisearch_master_key),
        )
        .expect("meilisearch client"),
        session_cache: Cache::builder().max_capacity(200_000).build(),
    };

    if let Err(e) = meilisearch_indexer::full_reindex_all(&state.db_pool, &state.meilisearch).await {
        tracing::error!(error = %e, "Meilisearch startup indexing failed");
        std::process::exit(1);
    }

    let index_interval_minutes = state.config.meilisearch_index_interval_minutes;
    let pool = state.db_pool.clone();
    let meili = state.meilisearch.clone();
    tokio::spawn(async move {
        meilisearch_indexer::run_scheduler(pool, meili, index_interval_minutes).await;
    });

    let addr = SocketAddr::from(([0, 0, 0, 0], state.config.dms.port));

    let app: Router = api::router::build_router(state);
    tracing::info!(listen_addr = %addr, "Starting REST server");

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("bind");

    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("server error");
}

async fn shutdown_signal() {
    let _ = signal::ctrl_c().await;
    tracing::info!("Shutdown signal received");
}
