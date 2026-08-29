use chrono::{DateTime, TimeZone, Utc};
use meilisearch_sdk::{
    client::Client as MeilisearchClient,
    indexes::Index,
    settings::{FilterableAttribute, PaginationSetting, Settings},
};
use serde_json::Value;
use sqlx::{PgPool, Row};
use std::time::Duration;

#[derive(Debug, thiserror::Error)]
pub enum MeilisearchIndexError {
    #[error("database")]
    Database,

    #[error("meilisearch")]
    Meilisearch,
}

#[derive(Debug, Clone, Copy)]
pub enum IndexEntity {
    Files,
    Users,
    Folders,
    Categories,
}

impl IndexEntity {
    pub fn as_str(&self) -> &'static str {
        match self {
            IndexEntity::Files => "files",
            IndexEntity::Users => "users",
            IndexEntity::Folders => "folders",
            IndexEntity::Categories => "categories",
        }
    }

    pub fn primary_key(&self) -> &'static str {
        match self {
            IndexEntity::Files => "file_store_id",
            IndexEntity::Users => "app_user_id",
            IndexEntity::Folders => "file_group_id",
            IndexEntity::Categories => "file_category_id",
        }
    }
}

pub async fn ensure_checkpoint_table(pool: &PgPool) -> Result<(), MeilisearchIndexError> {
    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS dmsapp.meilisearch_index_checkpoint (
            entity TEXT PRIMARY KEY,
            last_indexed_at TIMESTAMPTZ NOT NULL
        )
        "#,
    )
    .execute(pool)
    .await
    .map_err(|_| MeilisearchIndexError::Database)?;

    Ok(())
}

pub async fn get_checkpoint(pool: &PgPool, entity: IndexEntity) -> Result<DateTime<Utc>, MeilisearchIndexError> {
    let row = sqlx::query(
        r#"
        SELECT last_indexed_at
        FROM dmsapp.meilisearch_index_checkpoint
        WHERE entity = $1
        "#,
    )
    .bind(entity.as_str())
    .fetch_optional(pool)
    .await
    .map_err(|_| MeilisearchIndexError::Database)?;

    match row {
        Some(r) => Ok(r
            .try_get::<DateTime<Utc>, _>("last_indexed_at")
            .map_err(|_| MeilisearchIndexError::Database)?),
        None => Ok(Utc
            .timestamp_opt(0, 0)
            .single()
            .unwrap_or_else(Utc::now)),
    }
}

pub async fn set_checkpoint(pool: &PgPool, entity: IndexEntity, ts: DateTime<Utc>) -> Result<(), MeilisearchIndexError> {
    sqlx::query(
        r#"
        INSERT INTO dmsapp.meilisearch_index_checkpoint (entity, last_indexed_at)
        VALUES ($1, $2)
        ON CONFLICT (entity) DO UPDATE SET last_indexed_at = EXCLUDED.last_indexed_at
        "#,
    )
    .bind(entity.as_str())
    .bind(ts)
    .execute(pool)
    .await
    .map_err(|_| MeilisearchIndexError::Database)?;

    Ok(())
}

pub async fn ensure_indexes(client: &MeilisearchClient) -> Result<(), MeilisearchIndexError> {
    for entity in [
        IndexEntity::Files,
        IndexEntity::Users,
        IndexEntity::Folders,
        IndexEntity::Categories,
    ] {
        let _ = client
            .create_index(entity.as_str(), Some(entity.primary_key()))
            .await;
    }

    Ok(())
}

pub async fn configure_index_settings(client: &MeilisearchClient) -> Result<(), MeilisearchIndexError> {
    for entity in [
        IndexEntity::Files,
        IndexEntity::Users,
        IndexEntity::Folders,
        IndexEntity::Categories,
    ] {
        let index = client.index(entity.as_str());

        let mut settings = Settings::default();
        settings.pagination = Some(PaginationSetting { max_total_hits: 10_000 });

        settings.searchable_attributes = Some(vec!["*".to_string()]);

        settings.filterable_attributes = Some(vec![
            FilterableAttribute::Attribute("is_active".to_string()),
            FilterableAttribute::Attribute("created_at".to_string()),
            FilterableAttribute::Attribute("updated_at".to_string()),
            FilterableAttribute::Attribute("file_type".to_string()),
        ]);

        settings.sortable_attributes = Some(vec![
            "created_at".to_string(),
            "updated_at".to_string(),
            "file_size".to_string(),
        ]);

        index
            .set_settings(&settings)
            .await
            .map_err(|_| MeilisearchIndexError::Meilisearch)?
            .wait_for_completion(client, None, None)
            .await
            .map_err(|_| MeilisearchIndexError::Meilisearch)?;
    }

    Ok(())
}

pub async fn full_reindex_all(pool: &PgPool, client: &MeilisearchClient) -> Result<(), MeilisearchIndexError> {
    let start = std::time::Instant::now();

    ensure_checkpoint_table(pool).await?;
    ensure_indexes(client).await?;
    configure_index_settings(client).await?;

    for entity in [
        IndexEntity::Files,
        IndexEntity::Users,
        IndexEntity::Folders,
        IndexEntity::Categories,
    ] {
        full_reindex_entity(pool, client, entity).await?;
        set_checkpoint(pool, entity, Utc::now()).await?;
    }

    tracing::info!(
        event = "meilisearch_full_reindex_completed",
        duration_ms = start.elapsed().as_millis() as u64,
        "Meilisearch full reindex completed"
    );

    Ok(())
}

async fn full_reindex_entity(
    pool: &PgPool,
    client: &MeilisearchClient,
    entity: IndexEntity,
) -> Result<(), MeilisearchIndexError> {
    let start = std::time::Instant::now();
    let index = client.index(entity.as_str());

    let mut offset: i64 = 0;
    let batch_size: i64 = 1000;

    loop {
        let docs = fetch_entity_batch(pool, entity, None, offset, batch_size).await?;
        if docs.is_empty() {
            break;
        }

        upsert_documents(client, &index, Some(entity.primary_key()), docs).await?;
        offset += batch_size;
    }

    tracing::info!(
        event = "meilisearch_entity_full_reindex_completed",
        entity = entity.as_str(),
        duration_ms = start.elapsed().as_millis() as u64,
        "Meilisearch entity full reindex completed"
    );

    Ok(())
}

pub async fn delta_sync_all(pool: &PgPool, client: &MeilisearchClient) -> Result<(), MeilisearchIndexError> {
    ensure_checkpoint_table(pool).await?;

    for entity in [
        IndexEntity::Files,
        IndexEntity::Users,
        IndexEntity::Folders,
        IndexEntity::Categories,
    ] {
        delta_sync_entity(pool, client, entity).await?;
    }

    Ok(())
}

async fn delta_sync_entity(
    pool: &PgPool,
    client: &MeilisearchClient,
    entity: IndexEntity,
) -> Result<(), MeilisearchIndexError> {
    let start = std::time::Instant::now();

    let last = get_checkpoint(pool, entity).await?;
    let index = client.index(entity.as_str());

    let mut offset: i64 = 0;
    let batch_size: i64 = 1000;
    let mut max_seen_ts: Option<DateTime<Utc>> = None;

    loop {
        let docs = fetch_entity_batch(pool, entity, Some(last), offset, batch_size).await?;
        if docs.is_empty() {
            break;
        }

        for d in &docs {
            if let Some(ts) = d
                .get("updated_at")
                .and_then(|v| v.as_str())
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|dt| dt.with_timezone(&Utc))
            {
                max_seen_ts = Some(max_seen_ts.map(|m| m.max(ts)).unwrap_or(ts));
            }
        }

        upsert_documents(client, &index, Some(entity.primary_key()), docs).await?;
        offset += batch_size;
    }

    if let Some(ts) = max_seen_ts {
        set_checkpoint(pool, entity, ts).await?;
    }

    tracing::info!(
        event = "meilisearch_entity_delta_sync_completed",
        entity = entity.as_str(),
        duration_ms = start.elapsed().as_millis() as u64,
        "Meilisearch entity delta sync completed"
    );

    Ok(())
}

pub async fn upsert_file_by_id(pool: &PgPool, client: &MeilisearchClient, file_store_id: i64) -> Result<(), MeilisearchIndexError> {
    let docs = fetch_file_store_by_id(pool, file_store_id).await?;
    if docs.is_empty() {
        return Ok(());
    }

    let index = client.index(IndexEntity::Files.as_str());
    upsert_documents(client, &index, Some(IndexEntity::Files.primary_key()), docs).await?;

    Ok(())
}

async fn upsert_documents(
    client: &MeilisearchClient,
    index: &Index,
    primary_key: Option<&str>,
    docs: Vec<Value>,
) -> Result<(), MeilisearchIndexError> {
    index
        .add_or_replace(&docs, primary_key)
        .await
        .map_err(|_| MeilisearchIndexError::Meilisearch)?
        .wait_for_completion(client, None, None)
        .await
        .map_err(|_| MeilisearchIndexError::Meilisearch)?;

    Ok(())
}

async fn fetch_entity_batch(
    pool: &PgPool,
    entity: IndexEntity,
    updated_after: Option<DateTime<Utc>>,
    offset: i64,
    limit: i64,
) -> Result<Vec<Value>, MeilisearchIndexError> {
    let (table, pk, updated_col) = match entity {
        IndexEntity::Files => ("dmsapp.file_store", "file_store_id", "updated_at"),
        IndexEntity::Users => ("dmsapp.app_user", "app_user_id", "updated_at"),
        IndexEntity::Folders => ("dmsapp.file_group", "file_group_id", "updated_at"),
        IndexEntity::Categories => ("dmsapp.file_category", "file_category_id", "updated_at"),
    };

    let base = format!(
        "SELECT row_to_json(t) as doc FROM {table} t {where_clause} ORDER BY t.{updated_col} ASC, t.{pk} ASC OFFSET $1 LIMIT $2",
        table = table,
        updated_col = updated_col,
        pk = pk,
        where_clause = if updated_after.is_some() {
            format!("WHERE t.{updated_col} > $3", updated_col = updated_col)
        } else {
            "".to_string()
        }
    );

    let rows = if let Some(ts) = updated_after {
        sqlx::query(&base)
            .bind(offset)
            .bind(limit)
            .bind(ts)
            .fetch_all(pool)
            .await
            .map_err(|_| MeilisearchIndexError::Database)?
    } else {
        sqlx::query(&base)
            .bind(offset)
            .bind(limit)
            .fetch_all(pool)
            .await
            .map_err(|_| MeilisearchIndexError::Database)?
    };

    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let doc: Value = r.try_get("doc").map_err(|_| MeilisearchIndexError::Database)?;
        out.push(doc);
    }

    Ok(out)
}

async fn fetch_file_store_by_id(pool: &PgPool, file_store_id: i64) -> Result<Vec<Value>, MeilisearchIndexError> {
    let rows = sqlx::query(
        r#"
        SELECT row_to_json(t) as doc
        FROM dmsapp.file_store t
        WHERE t.file_store_id = $1
        LIMIT 1
        "#,
    )
    .bind(file_store_id)
    .fetch_all(pool)
    .await
    .map_err(|_| MeilisearchIndexError::Database)?;

    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let doc: Value = r.try_get("doc").map_err(|_| MeilisearchIndexError::Database)?;
        out.push(doc);
    }

    Ok(out)
}

pub async fn run_scheduler(pool: PgPool, client: MeilisearchClient, interval_minutes: u64) {
    let interval = Duration::from_secs(interval_minutes.saturating_mul(60).max(1));
    let mut backoff = Duration::from_secs(1);

    loop {
        tokio::time::sleep(interval).await;

        let t0 = std::time::Instant::now();
        match delta_sync_all(&pool, &client).await {
            Ok(()) => {
                tracing::info!(
                    event = "meilisearch_delta_sync_success",
                    duration_ms = t0.elapsed().as_millis() as u64,
                    "Meilisearch delta sync succeeded"
                );
                backoff = Duration::from_secs(1);
            }
            Err(e) => {
                tracing::error!(
                    event = "meilisearch_delta_sync_failure",
                    error = %e,
                    backoff_ms = backoff.as_millis() as u64,
                    "Meilisearch delta sync failed"
                );
                tokio::time::sleep(backoff).await;
                backoff = (backoff * 2).min(Duration::from_secs(60));
            }
        }
    }
}
