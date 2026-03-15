use thiserror::Error;

#[derive(Debug, Error)]
pub enum StartupError {
    #[error(transparent)]
    Config(#[from] crate::config::app_config::ConfigError),

    #[error("Database connection failed: {0}")]
    Database(String),

    #[error("Alfresco service unreachable at {0}")]
    Alfresco(String),

    #[error("Database seed failed in file: {0}")]
    Seed(String),

    #[error("System error: {0}")]
    System(String),
}
