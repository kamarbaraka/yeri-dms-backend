use std::time::Duration;

use reqwest::Client;

use crate::startup::startup_error::StartupError;

pub fn build_http_client(timeout: Duration, accept_invalid_certs: bool) -> Result<Client, StartupError> {
    reqwest::Client::builder()
        .timeout(timeout)
        .danger_accept_invalid_certs(accept_invalid_certs)
        .build()
        .map_err(|e| StartupError::System(e.to_string()))
}
