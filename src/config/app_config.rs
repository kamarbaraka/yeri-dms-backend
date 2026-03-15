use std::env;
use std::path::{Path, PathBuf};

use thiserror::Error;

#[derive(Debug, Clone)]
pub struct DatabaseConfig {
    pub host: String,
    pub name: String,
    pub user: String,
    pub password: String,
    pub seed_dir: PathBuf,
    pub schema: String,
    pub seed_enabled: bool,
}

#[derive(Debug, Clone)]
pub struct AlfrescoConfig {
    pub protocol: String,
    pub host: String,
    pub port: u16,
}

#[derive(Debug, Clone)]
pub struct CorsConfig {
    pub allowed_origins: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct SslBypassConfig {
    pub hosts: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub database: DatabaseConfig,
    pub alfresco: AlfrescoConfig,
    pub cors: CorsConfig,
    pub ssl_bypass: SslBypassConfig,
    pub server_port: u16,
    pub jwt_secret: String,
    pub jwt_expiry_ms: u64,
}

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("Missing required environment variables:\n{0}")]
    MissingRequiredVars(String),

    #[error("Invalid environment variable {var}: {reason}")]
    InvalidVar { var: String, reason: String },
}

impl AppConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        let required = [
            "DB_HOST",
            "DB_NAME",
            "DB_USER",
            "DB_PASSWORD",
            "DB_SEED_DIR",
            "SSL_BYPASS_LIST",
            "ALLOWED_CORS_ORIGINS",
            "ALFRESCO_PROTOCOL",
            "ALFRESCO_HOST",
            "ALFRESCO_PORT",
            "JWT_SECRET",
        ];

        let mut missing: Vec<&str> = Vec::new();
        for k in required {
            match env::var(k) {
                Ok(v) if !v.trim().is_empty() => {}
                _ => missing.push(k),
            }
        }
        if !missing.is_empty() {
            return Err(ConfigError::MissingRequiredVars(missing.join("\n")));
        }

        let db_host = get_required("DB_HOST")?;
        let db_name = get_required("DB_NAME")?;
        let db_user = get_required("DB_USER")?;
        let db_password = get_required("DB_PASSWORD")?;

        let seed_dir_raw = get_required("DB_SEED_DIR")?;
        let seed_dir = PathBuf::from(seed_dir_raw.trim());
        if !is_valid_directory(&seed_dir) {
            return Err(ConfigError::InvalidVar {
                var: "DB_SEED_DIR".to_string(),
                reason: "must point to a valid directory".to_string(),
            });
        }

        let seed_enabled = env::var("DB_SEED_ENABLED")
            .ok()
            .map(|v| parse_bool(&v))
            .unwrap_or(true);

        let ssl_bypass_hosts = parse_list_var("SSL_BYPASS_LIST")?;
        let allowed_origins = parse_list_var("ALLOWED_CORS_ORIGINS")?;

        let alfresco_protocol = get_required("ALFRESCO_PROTOCOL")?;
        let alfresco_host = get_required("ALFRESCO_HOST")?;
        let alfresco_port_raw = get_required("ALFRESCO_PORT")?;
        let alfresco_port: u16 = alfresco_port_raw.trim().parse().map_err(|_| {
            ConfigError::InvalidVar {
                var: "ALFRESCO_PORT".to_string(),
                reason: "must be a valid numeric port".to_string(),
            }
        })?;

        let server_port = env::var("SERVER_PORT")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .map(|v| {
                v.parse::<u16>().map_err(|_| ConfigError::InvalidVar {
                    var: "SERVER_PORT".to_string(),
                    reason: "must be a valid numeric port".to_string(),
                })
            })
            .transpose()?
            .unwrap_or(8080);

        let jwt_secret = get_required("JWT_SECRET")?;
        let jwt_expiry_ms = match env::var("JWT_EXPIRY_MS") {
            Ok(v) => {
                let v = v.trim();
                if v.is_empty() {
                    None
                } else {
                    Some(v.parse::<u64>().map_err(|_| ConfigError::InvalidVar {
                        var: "JWT_EXPIRY_MS".to_string(),
                        reason: "must be a valid number of milliseconds".to_string(),
                    })?)
                }
            }
            Err(_) => None,
        };

        let jwt_expiry_ms = match jwt_expiry_ms {
            Some(ms) => ms,
            None => match env::var("JWT_EXP_SECONDS") {
                Ok(v) => {
                    let v = v.trim();
                    if v.is_empty() {
                        3600 * 1000
                    } else {
                        let secs = v.parse::<u64>().map_err(|_| ConfigError::InvalidVar {
                            var: "JWT_EXP_SECONDS".to_string(),
                            reason: "must be a valid number of seconds".to_string(),
                        })?;
                        secs.saturating_mul(1000)
                    }
                }
                Err(_) => 3600 * 1000,
            },
        };

        Ok(Self {
            database: DatabaseConfig {
                host: db_host,
                name: db_name,
                user: db_user,
                password: db_password,
                seed_dir,
                schema: "dmsapp".to_string(),
                seed_enabled,
            },
            alfresco: AlfrescoConfig {
                protocol: alfresco_protocol,
                host: alfresco_host,
                port: alfresco_port,
            },
            cors: CorsConfig { allowed_origins },
            ssl_bypass: SslBypassConfig {
                hosts: ssl_bypass_hosts,
            },
            server_port,
            jwt_secret,
            jwt_expiry_ms,
        })
    }

    pub fn alfresco_base_url(&self) -> String {
        format!(
            "{}://{}:{}",
            self.alfresco.protocol.trim(),
            self.alfresco.host.trim(),
            self.alfresco.port
        )
    }

    pub fn database_url(&self) -> String {
        format!(
            "postgres://{}:{}@{}/{}",
            url_encode(&self.database.user),
            url_encode(&self.database.password),
            self.database.host.trim(),
            self.database.name.trim(),
        )
    }

    pub fn should_bypass_ssl_for_host(&self, host: &str) -> bool {
        let host = host.trim();
        self.ssl_bypass
            .hosts
            .iter()
            .any(|h| h.eq_ignore_ascii_case(host))
    }
}

fn get_required(key: &str) -> Result<String, ConfigError> {
    let v = env::var(key).map_err(|_| ConfigError::MissingRequiredVars(key.to_string()))?;
    let trimmed = v.trim();
    if trimmed.is_empty() {
        return Err(ConfigError::InvalidVar {
            var: key.to_string(),
            reason: "must not be empty".to_string(),
        });
    }
    Ok(trimmed.to_string())
}

fn parse_list_var(key: &str) -> Result<Vec<String>, ConfigError> {
    let raw = get_required(key)?;
    Ok(raw
        .split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect())
}

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

pub fn is_valid_directory(path: &Path) -> bool {
    path.exists() && path.is_dir()
}

fn parse_bool(raw: &str) -> bool {
    matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "y" | "on"
    )
}
