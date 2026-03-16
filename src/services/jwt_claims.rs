use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JwtCustomClaims {
    pub app_user_id: i64,
    pub user_session_id: i64,
    pub username: String,
    pub roles: Vec<String>,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub email: String,
}
