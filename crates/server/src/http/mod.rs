mod error;
mod health;
mod notes;

use std::sync::Arc;

use axum::{
    Router,
    extract::DefaultBodyLimit,
    http::{
        Method,
        header::{AUTHORIZATION, CONTENT_TYPE},
    },
    routing::{get, post},
};
use notes_service::NoteService;
use sqlx::SqlitePool;
use tower_http::{
    compression::CompressionLayer,
    cors::{AllowOrigin, CorsLayer},
};

pub use error::ApiError;

use crate::{config::ServerConfig, lifecycle::Lifecycle, middleware::REQUEST_ID_HEADER};

pub struct HttpDeps {
    pub notes: Arc<NoteService>,
    pub pool: SqlitePool,
    pub lifecycle: Lifecycle,
}

pub fn routes(deps: HttpDeps, config: &ServerConfig) -> Router {
    let note_routes = Router::new()
        .route("/v1/notes", post(notes::create).get(notes::list))
        .route(
            "/v1/notes/{id}",
            get(notes::get).patch(notes::update).delete(notes::delete),
        )
        .with_state(deps.notes);

    let probe_routes = Router::new()
        .route("/livez", get(health::live))
        .route("/readyz", get(health::ready))
        .with_state(health::ProbeState {
            pool: deps.pool,
            lifecycle: deps.lifecycle,
        });

    let router = note_routes
        .merge(probe_routes)
        .layer(DefaultBodyLimit::max(config.max_request_bytes))
        .layer(CompressionLayer::new());

    match cors_layer(config) {
        Some(cors) => router.layer(cors),
        None => router,
    }
}

fn cors_layer(config: &ServerConfig) -> Option<CorsLayer> {
    if config.cors_allowed_origins.is_empty() {
        return None;
    }
    Some(
        CorsLayer::new()
            .allow_origin(AllowOrigin::list(config.cors_allowed_origins.clone()))
            .allow_methods([Method::GET, Method::POST, Method::PATCH, Method::DELETE])
            .allow_headers([CONTENT_TYPE, AUTHORIZATION, REQUEST_ID_HEADER])
            .expose_headers([REQUEST_ID_HEADER]),
    )
}
