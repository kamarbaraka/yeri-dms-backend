use std::path::{Path, PathBuf};

use sqlx::{PgPool, Postgres, Transaction};
use tokio::fs;
use tokio::process::Command;

use crate::startup::startup_error::StartupError;

#[derive(Clone, Debug)]
pub struct DbSeedConnectionParams {
    pub host: String,
    pub user: String,
    pub password: String,
    pub database: String,
}

pub async fn seed_database(
    pool: &PgPool,
    seed_dir: &Path,
    conn: DbSeedConnectionParams,
) -> Result<(), StartupError> {
    let mut entries = fs::read_dir(seed_dir)
        .await
        .map_err(|e| StartupError::System(e.to_string()))?;

    let mut files: Vec<PathBuf> = Vec::new();
    while let Some(entry) = entries
        .next_entry()
        .await
        .map_err(|e| StartupError::System(e.to_string()))?
    {
        let path = entry.path();
        if path.is_file() {
            if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                if ext.eq_ignore_ascii_case("sql") || ext.eq_ignore_ascii_case("dmp") {
                    files.push(path);
                }
            }
        }
    }

    files.sort_by(|a, b| {
        let af = a.file_name().and_then(|s| s.to_str()).unwrap_or("");
        let bf = b.file_name().and_then(|s| s.to_str()).unwrap_or("");
        af.cmp(bf)
    });

    for file_path in files {
        let file_name = file_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("<unknown>")
            .to_string();

        let ext = file_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        if ext == "dmp" {
            tracing::info!(seed_file = %file_name, "Executing seed file");
            seed_dump_via_pg_restore(&conn, &file_path, &file_name).await?;
            continue;
        }

        tracing::info!(seed_file = %file_name, "Executing seed file");

        let sql = fs::read_to_string(&file_path)
            .await
            .map_err(|e| StartupError::Seed(format!("{} ({})", file_name, e)))?;

        let mut tx: Transaction<'_, Postgres> = pool
            .begin()
            .await
            .map_err(|e| StartupError::Seed(format!("{} ({})", file_name, e)))?;

        let result = sqlx::query(&sql).execute(&mut *tx).await;
        match result {
            Ok(_) => {
                tx.commit()
                    .await
                    .map_err(|e| StartupError::Seed(format!("{} ({})", file_name, e)))?;
            }
            Err(_e) => {
                let _ = tx.rollback().await;
                return Err(StartupError::Seed(file_name));
            }
        }
    }

    Ok(())
}

async fn seed_dump_via_pg_restore(
    conn: &DbSeedConnectionParams,
    file_path: &Path,
    file_name: &str,
) -> Result<(), StartupError> {
    let output = Command::new("pg_restore")
        .arg("--single-transaction")
        .arg("--no-owner")
        .arg("--no-privileges")
        .arg("--host")
        .arg(conn.host.as_str())
        .arg("--username")
        .arg(conn.user.as_str())
        .arg("--dbname")
        .arg(conn.database.as_str())
        .arg(file_path.as_os_str())
        .env("PGPASSWORD", conn.password.as_str())
        .output()
        .await
        .map_err(|e| StartupError::Seed(format!("{} ({})", file_name, e)))?;

    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        tracing::error!(seed_file = %file_name, pg_restore_stderr = %stderr, "pg_restore failed");
        Err(StartupError::Seed(file_name.to_string()))
    }
}
