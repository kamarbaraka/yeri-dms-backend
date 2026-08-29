use axum::{routing::{get, post}, Router};

use crate::{api::controllers::file_group_controller, AppState};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/create", post(file_group_controller::create))
        .route("/all", get(file_group_controller::list_all))
        .route("/search", get(crate::api::controllers::search_controller::folder_search))
        .route("/{file_group_id}", get(file_group_controller::details))
        .route(
            "/{file_group_id}/suspend",
            post(file_group_controller::suspend),
        )
        .route(
            "/{file_group_id}/activate",
            post(file_group_controller::activate),
        )
}
