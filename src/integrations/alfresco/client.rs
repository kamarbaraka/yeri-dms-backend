use std::time::{Duration, Instant};

use isahc::AsyncReadResponseExt;
use serde_json::Value;

use crate::{
    config::app_config::AppConfig,
    infrastructure::http::isahc_client::build_http_client,
    startup::startup_error::StartupError,
};

#[derive(Clone)]
pub struct AlfrescoClient {
    base_url: String,
    strict_client: isahc::HttpClient,
    insecure_client: isahc::HttpClient,
}

impl AlfrescoClient {
    pub fn new(config: &AppConfig, timeout: Duration) -> Result<Self, StartupError> {
        let strict_client = build_http_client(timeout, false)?;
        let insecure_client = build_http_client(timeout, true)?;

        Ok(Self {
            base_url: config.alfresco_base_url(),
            strict_client,
            insecure_client,
        })
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub async fn discovery_check(
        &self,
        bypass_ssl: bool,
    ) -> Result<(u16, Duration), StartupError> {
        let url = format!(
            "{}/alfresco/api/-default-/public/alfresco/versions/1/discovery",
            self.base_url.trim_end_matches('/')
        );

        let client = if bypass_ssl {
            &self.insecure_client
        } else {
            &self.strict_client
        };

        let start = Instant::now();
        let mut response = client
            .get_async(&url)
            .await
            .map_err(|_| StartupError::Alfresco(url.clone()))?;

        let status = response.status().as_u16();
        let _body: Value = response
            .json()
            .await
            .map_err(|_| StartupError::Alfresco(url.clone()))?;

        let elapsed = start.elapsed();

        if status >= 200 && status < 300 {
            Ok((status, elapsed))
        } else {
            Err(StartupError::Alfresco(format!("{} (status={})", url, status)))
        }
    }
}
