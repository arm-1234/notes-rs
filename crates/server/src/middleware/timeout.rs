use std::time::Duration;

use axum::{
    body::Body,
    extract::{Request, State},
    middleware::Next,
    response::{IntoResponse, Response},
};
use tonic::Status;

use crate::{http::ApiError, protocol::Protocol};

const TIMEOUT_MESSAGE: &str = "request timed out";

pub async fn enforce(State(limit): State<Duration>, request: Request, next: Next) -> Response {
    let protocol = Protocol::of(&request);
    match tokio::time::timeout(limit, next.run(request)).await {
        Ok(response) => response,
        Err(_) => {
            tracing::warn!(timeout_ms = limit.as_millis(), "request exceeded timeout");
            timeout_response(protocol)
        }
    }
}

fn timeout_response(protocol: Protocol) -> Response {
    let status = Status::deadline_exceeded(TIMEOUT_MESSAGE);
    match protocol {
        Protocol::Grpc => status.into_http::<Body>(),
        Protocol::Http => ApiError::from(status).into_response(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use axum::{
        Router,
        http::{StatusCode, header::CONTENT_TYPE},
        middleware::from_fn_with_state,
        routing::get,
    };
    use tower::ServiceExt;

    use super::*;

    const LIMIT: Duration = Duration::from_millis(20);

    fn slow_router() -> Router {
        Router::new()
            .route(
                "/slow",
                get(|| async {
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    "late"
                }),
            )
            .route("/fast", get(|| async { "quick" }))
            .layer(from_fn_with_state(LIMIT, enforce))
    }

    fn request(path: &str, content_type: &str) -> Request {
        Request::builder()
            .uri(path)
            .header(CONTENT_TYPE, content_type)
            .body(Body::empty())
            .unwrap()
    }

    #[tokio::test]
    async fn slow_http_request_gets_504_envelope() {
        let response = slow_router()
            .oneshot(request("/slow", "application/json"))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::GATEWAY_TIMEOUT);
    }

    #[tokio::test]
    async fn slow_grpc_request_gets_deadline_exceeded() {
        let response = slow_router()
            .oneshot(request("/slow", "application/grpc"))
            .await
            .unwrap();

        assert_eq!(response.headers()["grpc-status"], "4");
    }

    #[tokio::test]
    async fn fast_request_passes_through() {
        let response = slow_router()
            .oneshot(request("/fast", "application/json"))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
    }
}
