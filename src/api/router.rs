use axum::{
    routing::get,
    Router,
};
use tower::ServiceBuilder;
use tower_http::{
    cors::{Any, CorsLayer},
    trace::TraceLayer,
};

use crate::{
    observability::{handlers, middleware::metrics_middleware},
    api::routes,
    AppState,
};

pub fn build_router(state: AppState) -> Router {
    let cors = if state.config.cors.allowed_origins.is_empty() {
        CorsLayer::new()
            .allow_methods(Any)
            .allow_headers(Any)
            .allow_origin(Any)
    } else {
        let allowlist = state.config.cors.allowed_origins.clone();
        CorsLayer::new()
            .allow_methods(Any)
            .allow_headers(Any)
            .allow_origin(tower_http::cors::AllowOrigin::predicate(
                move |origin, _| {
                    origin
                        .to_str()
                        .ok()
                        .is_some_and(|o| allowlist.iter().any(|a| a == o))
                },
            ))
    };

    Router::new()
        .route("/health", get(handlers::health))
        .route("/ready", get(handlers::ready))
        .route("/metrics", get(handlers::metrics_endpoint))
        .nest("/auth", routes::auth_routes::router())
        .nest("/category", routes::category_routes::router())
        .nest("/file", routes::file_routes::router())
        .nest("/group", routes::group_routes::router())
        .nest("/role", routes::role_routes::router())
        .nest("/user", routes::user_routes::router())
        .with_state(state)
        .layer(
            ServiceBuilder::new()
                .layer(axum::middleware::from_fn(metrics_middleware))
                .layer(TraceLayer::new_for_http())
                .layer(cors),
        )
}
