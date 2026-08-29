use axum::{routing::get, Router};

use crate::{api::controllers::file_store_controller, AppState};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/{*path}", get(file_store_controller::download))
}
