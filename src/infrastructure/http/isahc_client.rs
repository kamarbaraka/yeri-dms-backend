use std::time::Duration;

use isahc::{config::{Configurable, SslOption}, HttpClient};

use crate::startup::startup_error::StartupError;

pub fn build_http_client(timeout: Duration, accept_invalid_certs: bool) -> Result<HttpClient, StartupError> {
    let mut builder = HttpClient::builder();
    builder = builder.timeout(timeout);

    if accept_invalid_certs {
        builder = builder.ssl_options(SslOption::DANGER_ACCEPT_INVALID_CERTS);
    }

    builder
        .build()
        .map_err(|e| StartupError::System(e.to_string()))
}
