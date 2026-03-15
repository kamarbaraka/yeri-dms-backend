use thiserror::Error;

#[derive(Debug, Error)]
pub enum AuthError {
    #[error("invalid_credentials")]
    InvalidCredentials,

    #[error("account_disabled")]
    AccountDisabled,

    #[error("database_error")]
    DatabaseError,

    #[error("system_error")]
    SystemError,
}
