use axum::{
    Router,
    extract::Request,
    response::{IntoResponse, Response},
};
use tonic::service::Routes;
use tower::ServiceExt;

use crate::{http::ApiError, protocol::Protocol};

pub fn combine(http_routes: Router, grpc_routes: Routes) -> Router {
    http_routes.fallback(move |request: Request| dispatch(grpc_routes.clone(), request))
}

async fn dispatch(grpc_routes: Routes, request: Request) -> Response {
    if Protocol::of(&request) != Protocol::Grpc {
        return ApiError::route_not_found().into_response();
    }
    match grpc_routes.oneshot(request).await {
        Ok(response) => response.into_response(),
        Err(never) => match never {},
    }
}
