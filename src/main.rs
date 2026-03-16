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
use integrations::alfresco::client::AlfrescoClient;
use infrastructure::http::reqwest_client::build_http_client;

#[derive(Clone)]
pub struct AppState {
    pub config: AppConfig,
    pub db_pool: PgPool,
    pub alfresco: AlfrescoClient,
    pub alfresco_http_client: reqwest::Client,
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
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "Startup initialization failed");
            std::process::exit(1);
        }
    };

    let state = AppState {
        config: initialized.config,
        db_pool: initialized.db_pool,
        alfresco: initialized.alfresco,
        alfresco_http_client: build_http_client(std::time::Duration::from_secs(30), false)
            .expect("http client"),
    };

    let addr = SocketAddr::from(([0, 0, 0, 0], state.config.server_port));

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
