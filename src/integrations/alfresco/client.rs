use std::time::{Duration, Instant};

use reqwest::StatusCode;
use serde::{Deserialize, Serialize};

use crate::{
    config::app_config::AppConfig,
    infrastructure::http::reqwest_client::build_http_client,
    startup::startup_error::StartupError,
};

#[derive(Clone)]
pub struct AlfrescoClient {
    base_url: String,
    strict_client: reqwest::Client,
    insecure_client: reqwest::Client,
}

#[derive(Debug, thiserror::Error)]
pub enum AlfrescoApiError {
    #[error("unauthorized")]
    Unauthorized,

    #[error("conflict")]
    Conflict,

    #[error("unexpected_status")]
    UnexpectedStatus(u16),

    #[error("http")]
    Http,

    #[error("invalid_response")]
    InvalidResponse,
}

#[derive(Debug, Clone, Serialize)]
pub struct CreatePersonPayload {
    pub id: String,
    #[serde(rename = "firstName")]
    pub first_name: Option<String>,
    #[serde(rename = "lastName")]
    pub last_name: Option<String>,
    pub description: Option<String>,
    pub email: String,
    pub enabled: bool,
    #[serde(rename = "emailNotificationsEnabled")]
    pub email_notifications_enabled: bool,
    pub password: String,
}

#[derive(Debug, Deserialize)]
struct CreatePersonResponse {
    entry: CreatePersonEntry,
}

#[derive(Debug, Deserialize)]
struct CreatePersonEntry {
    id: String,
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
        let response = client
            .get(url.clone())
            .send()
            .await
            .map_err(|e| StartupError::Alfresco(format!("{} ({})", url.clone(), e)))?;

        let status = response.status().as_u16();

        let elapsed = start.elapsed();

        Ok((status, elapsed))
    }

    pub async fn create_person(
        &self,
        bypass_ssl: bool,
        authorization_header: &str,
        payload: CreatePersonPayload,
    ) -> Result<String, AlfrescoApiError> {
        let url = format!(
            "{}/alfresco/api/-default-/public/alfresco/versions/1/people",
            self.base_url.trim_end_matches('/')
        );

        let client = if bypass_ssl {
            &self.insecure_client
        } else {
            &self.strict_client
        };

        let res = client
            .post(url)
            .header(reqwest::header::AUTHORIZATION, authorization_header)
            .json(&payload)
            .send()
            .await
            .map_err(|_| AlfrescoApiError::Http)?;

        if res.status() == StatusCode::UNAUTHORIZED || res.status() == StatusCode::FORBIDDEN {
            return Err(AlfrescoApiError::Unauthorized);
        }

        if res.status() == StatusCode::CONFLICT {
            return Err(AlfrescoApiError::Conflict);
        }

        if res.status() != StatusCode::CREATED {
            return Err(AlfrescoApiError::UnexpectedStatus(res.status().as_u16()));
        }

        let body: CreatePersonResponse = res.json().await.map_err(|_| AlfrescoApiError::InvalidResponse)?;
        if body.entry.id.trim().is_empty() {
            return Err(AlfrescoApiError::InvalidResponse);
        }

        Ok(body.entry.id)
    }
}
