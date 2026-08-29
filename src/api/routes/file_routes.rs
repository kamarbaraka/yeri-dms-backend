use axum::{
    routing::{delete, get, post},
    Router,
};

use crate::{api::controllers::file_store_controller, AppState};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/upload", post(file_store_controller::upload))
        .route("/all", get(file_store_controller::list_all))
        .route("/search", get(crate::api::controllers::search_controller::file_search))
        .route("/{file_store_id}", get(file_store_controller::details))
        .route("/{file_store_id}", delete(file_store_controller::delete))
}
