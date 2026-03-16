use reqwest::{multipart, Client, StatusCode};
use serde::Deserialize;

use crate::config::app_config::AppConfig;

#[derive(Debug, Clone)]
pub struct CmisClient {
    http: Client,
    base_url: String,
}

#[derive(Debug, Clone)]
pub struct CreatedFolder {
    pub object_id: String,
    pub path: String,
    pub name: String,
}

#[derive(Debug, thiserror::Error)]
pub enum CmisError {
    #[error("cmis_http_error")]
    Http,
    #[error("cmis_unauthorized")]
    Unauthorized,
    #[error("cmis_conflict")]
    Conflict,
    #[error("cmis_unexpected_status")]
    UnexpectedStatus(StatusCode),
    #[error("cmis_invalid_response")]
    InvalidResponse,
}

impl CmisClient {
    pub fn new(http: Client, config: &AppConfig) -> Self {
        Self {
            http,
            base_url: config.alfresco_base_url(),
        }
    }

    pub async fn create_shared_folder(
        &self,
        cmis_basic_auth_token: &str,
        name: &str,
    ) -> Result<CreatedFolder, CmisError> {
        let url = format!(
            "{}/alfresco/api/-default-/public/cmis/versions/1.1/browser/root/Shared/",
            self.base_url.trim_end_matches('/')
        );

        let form = multipart::Form::new()
            .text("cmisaction", "createFolder")
            .text("propertyId[0]", "cmis:objectTypeId")
            .text("propertyValue[0]", "cmis:folder")
            .text("propertyId[1]", "cmis:name")
            .text("propertyValue[1]", name.to_string());

        let auth_header_value = if cmis_basic_auth_token
            .trim_start()
            .to_ascii_lowercase()
            .starts_with("basic ")
        {
            cmis_basic_auth_token.to_string()
        } else {
            format!("Basic {}", cmis_basic_auth_token)
        };

        let res = self
            .http
            .post(&url)
            .header(reqwest::header::AUTHORIZATION, auth_header_value)
            .multipart(form)
            .send()
            .await
            .map_err(|_| CmisError::Http)?;

        if res.status() == StatusCode::UNAUTHORIZED || res.status() == StatusCode::FORBIDDEN {
            return Err(CmisError::Unauthorized);
        }

        if res.status() == StatusCode::CONFLICT {
            return Err(CmisError::Conflict);
        }

        if res.status() != StatusCode::CREATED {
            return Err(CmisError::UnexpectedStatus(res.status()));
        }

        let payload: CmisCreateFolderResponse = res.json().await.map_err(|_| CmisError::InvalidResponse)?;

        let object_id = payload
            .properties
            .cmis_object_id
            .value
            .ok_or(CmisError::InvalidResponse)?;
        let path = payload
            .properties
            .cmis_path
            .value
            .ok_or(CmisError::InvalidResponse)?;
        let cmis_name = payload
            .properties
            .cmis_name
            .value
            .ok_or(CmisError::InvalidResponse)?;

        Ok(CreatedFolder {
            object_id,
            path,
            name: cmis_name,
        })
    }
}

#[derive(Debug, Deserialize)]
struct CmisCreateFolderResponse {
    properties: CmisProperties,
}

#[derive(Debug, Deserialize)]
struct CmisProperties {
    #[serde(rename = "cmis:objectId")]
    cmis_object_id: CmisPropertyValue,

    #[serde(rename = "cmis:path")]
    cmis_path: CmisPropertyValue,

    #[serde(rename = "cmis:name")]
    cmis_name: CmisPropertyValue,
}

#[derive(Debug, Deserialize)]
struct CmisPropertyValue {
    value: Option<String>,
}

