use axum::{routing::post, Router};

use crate::{api::controllers::auth_controller, AppState};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/login", post(auth_controller::login))
        .route("/logout", post(auth_controller::logout))
}
