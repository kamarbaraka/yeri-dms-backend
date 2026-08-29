use axum::{
    routing::{get, post},
    Router,
};

use crate::{api::controllers::file_category_controller, AppState};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/create", post(file_category_controller::create))
        .route("/all", get(file_category_controller::list_all))
        .route("/search", get(crate::api::controllers::search_controller::category_search))
        .route("/{file_category_id}", get(file_category_controller::details))
        .route(
            "/{file_category_id}/suspend",
            post(file_category_controller::suspend),
        )
        .route(
            "/{file_category_id}/activate",
            post(file_category_controller::activate),
        )
}
