use axum::{
    routing::{get, post},
    Router,
};

use crate::{api::controllers::user_controller, AppState};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/create", post(user_controller::create))
        .route("/all", get(user_controller::list_all))
        .route("/search", get(crate::api::controllers::search_controller::user_search))
        .route("/{app_user_id}", get(user_controller::details))
        .route("/{app_user_id}/suspend", post(user_controller::suspend))
        .route("/{app_user_id}/activate", post(user_controller::activate))
}
