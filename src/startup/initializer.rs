use std::time::Duration;

use sqlx::PgPool;

use crate::{
    config::app_config::AppConfig,
    infrastructure::database,
    integrations::alfresco::client::AlfrescoClient,
    observability::metrics,
    startup::{
        seed::{seed_database, DbSeedConnectionParams},
        startup_error::StartupError,
    },
};

pub struct InitializedApp {
    pub config: AppConfig,
    pub db_pool: PgPool,
    pub alfresco: AlfrescoClient,
}

pub async fn initialize() -> Result<InitializedApp, StartupError> {
    tracing::info!(stage = "configuration_validation", "Starting startup initialization");
    let config = AppConfig::from_env()?;

    tracing::info!(stage = "database_connectivity_check", "Verifying database connectivity");
    let db_pool = database::create_pool(
        &config.database_url(),
        &config.database.schema,
        Duration::from_secs(5),
    )
    .await?;
    database::verify_connectivity(&db_pool).await?;
    database::ensure_schema(&db_pool, &config.database.schema).await?;

    tracing::info!(stage = "alfresco_connectivity_check", "Verifying Alfresco connectivity");
    let alfresco = AlfrescoClient::new(&config, Duration::from_secs(5))?;

    let bypass_ssl = config.should_bypass_ssl_for_host(&config.alfresco.host);
    let (status, latency) = alfresco
        .discovery_check(bypass_ssl)
        .await
        .map_err(|e| StartupError::Alfresco(e.to_string()))?;
    metrics::observe_alfresco_latency("discovery", latency);
    tracing::info!(alfresco_status = status, stage = "alfresco_connectivity_check", "Alfresco reachable");

    if config.database.seed_enabled {
        tracing::info!(stage = "database_seeding", "Starting database seed");
        let seed_conn = DbSeedConnectionParams {
            host: config.database.host.clone(),
            user: config.database.user.clone(),
            password: config.database.password.clone(),
            database: config.database.name.clone(),
        };
        seed_database(&db_pool, &config.database.seed_dir, seed_conn).await?;
    } else {
        tracing::info!(stage = "database_seeding", "Database seeding disabled");
    }

    tracing::info!(stage = "application_ready_state", "Application startup completed successfully.");

    Ok(InitializedApp {
        config,
        db_pool,
        alfresco,
    })
}
