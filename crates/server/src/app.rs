use std::sync::Arc;

use axum::{
    Router,
    middleware::{from_fn, from_fn_with_state},
};
use notes_biz::NoteUsecase;
use notes_data::SqliteNoteRepo;
use notes_service::NoteService;
use sqlx::SqlitePool;
use thiserror::Error;

use crate::{
    config::ServerConfig,
    grpc,
    http::{self, HttpDeps},
    lifecycle::Lifecycle,
    middleware, router,
};

#[derive(Debug, Error)]
pub enum AppError {
    #[error("could not build gRPC reflection service: {0}")]
    Reflection(#[from] tonic_reflection::server::Error),
}

pub struct App {
    pub router: Router,
    pub lifecycle: Lifecycle,
}

pub async fn build_app(pool: SqlitePool, config: &ServerConfig) -> Result<App, AppError> {
    let repo = Arc::new(SqliteNoteRepo::new(pool.clone()));
    let usecase = Arc::new(NoteUsecase::new(repo));
    let notes = Arc::new(NoteService::new(usecase));

    let (grpc_routes, lifecycle) =
        grpc::routes(Arc::clone(&notes), config.max_request_bytes).await?;
    let http_routes = http::routes(
        HttpDeps {
            notes,
            pool,
            lifecycle: lifecycle.clone(),
        },
        config,
    );

    let router = router::combine(http_routes, grpc_routes)
        .layer(from_fn_with_state(
            config.request_timeout,
            middleware::timeout::enforce,
        ))
        .layer(middleware::panic::layer())
        .layer(from_fn(middleware::request_context::request_context));

    Ok(App { router, lifecycle })
}
