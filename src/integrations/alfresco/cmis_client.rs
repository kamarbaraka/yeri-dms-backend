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

#[derive(Debug, Clone)]
pub struct UploadedDocument {
    pub file_type: String,
    pub file_size: i64,
    pub cmis_stream_name: String,
    pub cmis_name: String,
    pub cmis_object_id: String,
    pub cmis_store: String,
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

    pub async fn upload_document(
        &self,
        cmis_basic_auth_token: &str,
        target_cmis_path: &str,
        file_name: &str,
        file_part: multipart::Part,
    ) -> Result<UploadedDocument, CmisError> {
        let url = format!(
            "{}/alfresco/api/-default-/public/cmis/versions/1.1/browser/root{}",
            self.base_url.trim_end_matches('/'),
            target_cmis_path
        );

        let form = multipart::Form::new()
            .text("cmisaction", "createDocument")
            .text("propertyId[0]", "cmis:objectTypeId")
            .text("propertyValue[0]", "cmis:document")
            .text("propertyId[1]", "cmis:name")
            .text("propertyValue[1]", file_name.to_string())
            .part("file", file_part);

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

        let payload: CmisCreateDocumentResponse = res.json().await.map_err(|_| CmisError::InvalidResponse)?;

        let file_type = payload
            .properties
            .cmis_content_stream_mime_type
            .value
            .ok_or(CmisError::InvalidResponse)?;
        let file_size = payload
            .properties
            .cmis_content_stream_length
            .value
            .ok_or(CmisError::InvalidResponse)?;
        let cmis_stream_name = payload
            .properties
            .cmis_content_stream_file_name
            .value
            .ok_or(CmisError::InvalidResponse)?;
        let cmis_name = payload
            .properties
            .cmis_name
            .value
            .ok_or(CmisError::InvalidResponse)?;
        let cmis_object_id = payload
            .properties
            .cmis_object_id
            .value
            .ok_or(CmisError::InvalidResponse)?;
        let cmis_store = payload
            .properties
            .cmis_content_stream_id
            .value
            .ok_or(CmisError::InvalidResponse)?;

        Ok(UploadedDocument {
            file_type,
            file_size,
            cmis_stream_name,
            cmis_name,
            cmis_object_id,
            cmis_store,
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
struct CmisCreateDocumentResponse {
    properties: CmisDocumentProperties,
}

#[derive(Debug, Deserialize)]
struct CmisDocumentProperties {
    #[serde(rename = "cmis:contentStreamMimeType")]
    cmis_content_stream_mime_type: CmisPropertyValue,

    #[serde(rename = "cmis:contentStreamLength")]
    cmis_content_stream_length: CmisPropertyValueI64,

    #[serde(rename = "cmis:contentStreamFileName")]
    cmis_content_stream_file_name: CmisPropertyValue,

    #[serde(rename = "cmis:name")]
    cmis_name: CmisPropertyValue,

    #[serde(rename = "cmis:objectId")]
    cmis_object_id: CmisPropertyValue,

    #[serde(rename = "cmis:contentStreamId")]
    cmis_content_stream_id: CmisPropertyValue,
}

#[derive(Debug, Deserialize)]
struct CmisPropertyValue {
    value: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CmisPropertyValueI64 {
    value: Option<i64>,
}

