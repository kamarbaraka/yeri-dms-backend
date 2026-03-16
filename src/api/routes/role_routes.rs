use axum::{
    routing::{get, post},
    Router,
};

use crate::{api::controllers::role_controller, AppState};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/all", get(role_controller::list_all))
        .route("/{user_role_id}", get(role_controller::details))
        .route("/{user_role_id}/suspend", post(role_controller::suspend))
        .route("/{user_role_id}/activate", post(role_controller::activate))
}
