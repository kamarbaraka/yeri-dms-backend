use std::time::Duration;

use sqlx::{
    postgres::{PgConnectOptions, PgPoolOptions},
    ConnectOptions,
    PgPool,
};

use crate::startup::startup_error::StartupError;

pub async fn create_pool(
    database_url: &str,
    schema: &str,
    timeout: Duration,
) -> Result<PgPool, StartupError> {
    let options = database_url
        .parse::<PgConnectOptions>()
        .map_err(|e| StartupError::Database(e.to_string()))?;

    let options = options
        .options([("search_path", schema)])
        .disable_statement_logging();

    let pool = PgPoolOptions::new()
        .acquire_timeout(timeout)
        .connect_with(options)
        .await
        .map_err(|e| StartupError::Database(e.to_string()))?;

    Ok(pool)
}

pub async fn verify_connectivity(pool: &PgPool) -> Result<(), StartupError> {
    sqlx::query("SELECT 1")
        .execute(pool)
        .await
        .map_err(|e| StartupError::Database(e.to_string()))?;

    Ok(())
}

pub async fn ensure_schema(pool: &PgPool, schema: &str) -> Result<(), StartupError> {
    let stmt = format!("CREATE SCHEMA IF NOT EXISTS {}", ident(schema));
    sqlx::query(&stmt)
        .execute(pool)
        .await
        .map_err(|e| StartupError::Database(e.to_string()))?;

    Ok(())
}

fn ident(s: &str) -> String {
    let cleaned = s.replace('"', "");
    format!("\"{}\"", cleaned)
}
