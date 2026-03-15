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

    let (mut migration, mut other): (Vec<PathBuf>, Vec<PathBuf>) = files
        .into_iter()
        .partition(|p| {
            p.file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case("migration.sql"))
        });

    migration.append(&mut other);

    for file_path in migration {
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

        let is_migration = file_name.eq_ignore_ascii_case("migration.sql");

        if ext == "dmp" {
            tracing::info!(seed_file = %file_name, "Executing seed file");
            match seed_dump_via_pg_restore(&conn, &file_path, &file_name).await {
                Ok(()) => {}
                Err(e) => {
                    if is_migration {
                        return Err(e);
                    }
                    tracing::error!(seed_file = %file_name, error = %e, "Seed file failed; continuing");
                    continue;
                }
            }
            continue;
        }

        tracing::info!(seed_file = %file_name, "Executing seed file");

        let sql = fs::read_to_string(&file_path)
            .await
            .map_err(|e| StartupError::Seed(format!("{} ({})", file_name, e)))?;

        let mut tx: Transaction<'_, Postgres> = match pool.begin().await {
            Ok(v) => v,
            Err(e) => {
                let err = StartupError::Seed(format!("{} ({})", file_name, e));
                if is_migration {
                    return Err(err);
                }
                tracing::error!(seed_file = %file_name, error = %err, "Seed file failed; continuing");
                continue;
            }
        };

        let exec_result = execute_sql_script(&mut tx, &sql).await;
        match exec_result {
            Ok(()) => {
                if let Err(e) = tx.commit().await {
                    let err = StartupError::Seed(format!("{} ({})", file_name, e));
                    if is_migration {
                        return Err(err);
                    }
                    tracing::error!(seed_file = %file_name, error = %err, "Seed file failed; continuing");
                    continue;
                }
            }
            Err(e) => {
                let _ = tx.rollback().await;
                let err = StartupError::Seed(format!("{} ({})", file_name, e));
                if is_migration {
                    return Err(StartupError::Seed(file_name));
                }
                tracing::error!(seed_file = %file_name, error = %err, "Seed file failed; continuing");
                continue;
            }
        }
    }

    Ok(())
}

async fn execute_sql_script(
    tx: &mut Transaction<'_, Postgres>,
    script: &str,
) -> Result<(), sqlx::Error> {
    let statements = split_sql_statements(script);
    for stmt in statements {
        let stmt = stmt.trim();
        if stmt.is_empty() {
            continue;
        }
        sqlx::query(stmt).execute(&mut **tx).await?;
    }
    Ok(())
}

fn split_sql_statements(script: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();

    let mut chars = script.chars().peekable();
    let mut in_single = false;
    let mut in_double = false;
    let mut in_line_comment = false;
    let mut in_block_comment = false;
    let mut dollar_tag: Option<String> = None;

    while let Some(c) = chars.next() {
        if in_line_comment {
            current.push(c);
            if c == '\n' {
                in_line_comment = false;
            }
            continue;
        }

        if in_block_comment {
            current.push(c);
            if c == '*' {
                if matches!(chars.peek(), Some('/')) {
                    current.push('/');
                    let _ = chars.next();
                    in_block_comment = false;
                }
            }
            continue;
        }

        if let Some(tag) = &dollar_tag {
            current.push(c);
            if c == '$' {
                if current.ends_with(tag) {
                    dollar_tag = None;
                }
            }
            continue;
        }

        if !in_single && !in_double {
            if c == '-' {
                if matches!(chars.peek(), Some('-')) {
                    current.push(c);
                    current.push('-');
                    let _ = chars.next();
                    in_line_comment = true;
                    continue;
                }
            }

            if c == '/' {
                if matches!(chars.peek(), Some('*')) {
                    current.push(c);
                    current.push('*');
                    let _ = chars.next();
                    in_block_comment = true;
                    continue;
                }
            }

            if c == '$' {
                let mut tag = String::from("$");
                let mut lookahead = String::new();
                while let Some(nc) = chars.peek() {
                    if *nc == '$' {
                        break;
                    }
                    if nc.is_alphanumeric() || *nc == '_' {
                        lookahead.push(*nc);
                        let _ = chars.next();
                    } else {
                        break;
                    }
                }
                if matches!(chars.peek(), Some('$')) {
                    tag.push_str(&lookahead);
                    tag.push('$');
                    current.push('$');
                    current.push_str(&lookahead);
                    current.push('$');
                    let _ = chars.next();
                    dollar_tag = Some(tag);
                    continue;
                }
                current.push('$');
                current.push_str(&lookahead);
                continue;
            }
        }

        if c == '\'' && !in_double {
            current.push(c);
            if in_single {
                if matches!(chars.peek(), Some('\'')) {
                    current.push('\'');
                    let _ = chars.next();
                } else {
                    in_single = false;
                }
            } else {
                in_single = true;
            }
            continue;
        }

        if c == '"' && !in_single {
            current.push(c);
            in_double = !in_double;
            continue;
        }

        if c == ';' && !in_single && !in_double {
            out.push(std::mem::take(&mut current));
            continue;
        }

        current.push(c);
    }

    if !current.trim().is_empty() {
        out.push(current);
    }

    out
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
