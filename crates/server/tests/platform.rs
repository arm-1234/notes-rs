#![allow(clippy::unwrap_used)]

mod common;

use axum::{body::Body, http::Request};
use notes_api::notes::v1::{CreateNoteRequest, GetNoteRequest};
use notes_server::admin;
use reqwest::{StatusCode, header};
use serde_json::{Value, json};
use tonic_health::pb::{
    HealthCheckRequest, health_check_response::ServingStatus, health_client::HealthClient,
};
use tower::ServiceExt;
use uuid::Uuid;

use common::{NOTES_SERVICE, TestServer, default_server_config};

async fn grpc_health(server: &TestServer, service: &str) -> i32 {
    HealthClient::new(server.channel().await)
        .check(HealthCheckRequest {
            service: service.to_owned(),
        })
        .await
        .unwrap()
        .into_inner()
        .status
}

#[tokio::test]
async fn probes_report_live_and_ready() {
    let server = TestServer::start().await;

    let live = server.http.get(server.url("/livez")).send().await.unwrap();
    let ready = server.http.get(server.url("/readyz")).send().await.unwrap();

    assert_eq!(live.status(), StatusCode::OK);
    assert_eq!(ready.status(), StatusCode::OK);
    assert_eq!(
        grpc_health(&server, NOTES_SERVICE).await,
        ServingStatus::Serving as i32
    );
    assert_eq!(
        grpc_health(&server, "").await,
        ServingStatus::Serving as i32
    );
}

#[tokio::test]
async fn draining_withdraws_readiness_on_both_protocols_but_stays_live() {
    let server = TestServer::start().await;

    server.lifecycle.begin_shutdown().await;
    let ready = server.http.get(server.url("/readyz")).send().await.unwrap();
    let live = server.http.get(server.url("/livez")).send().await.unwrap();

    assert_eq!(ready.status(), StatusCode::SERVICE_UNAVAILABLE);
    let body: Value = ready.json().await.unwrap();
    assert_eq!(body["reason"], "draining");
    assert_eq!(live.status(), StatusCode::OK);
    assert_eq!(
        grpc_health(&server, NOTES_SERVICE).await,
        ServingStatus::NotServing as i32
    );
    assert_eq!(
        grpc_health(&server, "").await,
        ServingStatus::NotServing as i32
    );
}

#[tokio::test]
async fn http_response_carries_generated_request_id() {
    let server = TestServer::start().await;

    let response = server.http.get(server.url("/livez")).send().await.unwrap();

    let request_id = response.headers()["x-request-id"].to_str().unwrap();
    assert!(Uuid::parse_str(request_id).is_ok());
}

#[tokio::test]
async fn caller_request_id_is_echoed() {
    let server = TestServer::start().await;

    let response = server
        .http
        .get(server.url("/v1/notes"))
        .header("x-request-id", "caller-123")
        .send()
        .await
        .unwrap();

    assert_eq!(response.headers()["x-request-id"], "caller-123");
}

#[tokio::test]
async fn oversized_request_id_is_replaced() {
    let server = TestServer::start().await;

    let response = server
        .http
        .get(server.url("/livez"))
        .header("x-request-id", "x".repeat(500))
        .send()
        .await
        .unwrap();

    let request_id = response.headers()["x-request-id"].to_str().unwrap();
    assert!(Uuid::parse_str(request_id).is_ok());
}

#[tokio::test]
async fn grpc_response_metadata_carries_request_id() {
    let server = TestServer::start().await;
    let mut client = server.grpc().await;

    let response = client
        .create_note(CreateNoteRequest {
            title: "traced".to_owned(),
            body: String::new(),
        })
        .await
        .unwrap();

    let request_id = response.metadata().get("x-request-id").unwrap();
    assert!(Uuid::parse_str(request_id.to_str().unwrap()).is_ok());
}

#[tokio::test]
async fn oversized_http_body_is_rejected_with_envelope() {
    let mut config = default_server_config();
    config.max_request_bytes = 1024;
    let server = TestServer::start_with(config).await;

    let response = server
        .http
        .post(server.url("/v1/notes"))
        .json(&json!({ "title": "big", "body": "x".repeat(4096) }))
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["error"]["status"], "PAYLOAD_TOO_LARGE");
}

#[tokio::test]
async fn oversized_grpc_message_is_rejected() {
    let mut config = default_server_config();
    config.max_request_bytes = 1024;
    let server = TestServer::start_with(config).await;
    let mut client = server.grpc().await;

    let err = client
        .create_note(CreateNoteRequest {
            title: "big".to_owned(),
            body: "x".repeat(4096),
        })
        .await
        .unwrap_err();

    assert_eq!(err.code(), tonic::Code::OutOfRange);
}

#[tokio::test]
async fn metrics_use_route_templates_for_both_protocols() {
    let server = TestServer::start().await;
    let created = server.post_note("metered").await;
    let id = created["id"].as_str().unwrap();
    server
        .http
        .get(server.url(&format!("/v1/notes/{id}")))
        .send()
        .await
        .unwrap();
    server
        .http
        .get(server.url("/v1/does-not-exist"))
        .send()
        .await
        .unwrap();
    server
        .grpc()
        .await
        .get_note(GetNoteRequest { id: id.to_owned() })
        .await
        .unwrap();

    let rendered = server.metrics.render();

    assert!(rendered.contains(r#"route="/v1/notes/{id}""#), "{rendered}");
    assert!(rendered.contains(r#"route="/notes.v1.NotesService/GetNote""#));
    assert!(rendered.contains(r#"protocol="grpc""#));
    assert!(rendered.contains(r#"route="unmatched""#));
    assert!(
        !rendered.contains(id),
        "raw ids must never become metric labels"
    );
    assert!(!rendered.contains("does-not-exist"));
    assert!(rendered.contains("server_request_duration_seconds_bucket"));
}

#[tokio::test]
async fn admin_router_serves_prometheus_text() {
    let server = TestServer::start().await;
    server.http.get(server.url("/livez")).send().await.unwrap();

    let response = admin::router(server.metrics.clone())
        .oneshot(
            Request::builder()
                .uri("/metrics")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert!(
        response.headers()[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("text/plain")
    );
}

#[tokio::test]
async fn cors_is_off_by_default_and_allows_configured_origins() {
    let closed = TestServer::start().await;
    let mut config = default_server_config();
    config.cors_allowed_origins = vec!["https://app.example".parse().unwrap()];
    let open = TestServer::start_with(config).await;

    let preflight = |server: &TestServer| {
        server
            .http
            .request(reqwest::Method::OPTIONS, server.url("/v1/notes"))
            .header("origin", "https://app.example")
            .header("access-control-request-method", "POST")
            .send()
    };
    let closed_response = preflight(&closed).await.unwrap();
    let open_response = preflight(&open).await.unwrap();

    assert!(
        closed_response
            .headers()
            .get("access-control-allow-origin")
            .is_none()
    );
    assert_eq!(
        open_response.headers()["access-control-allow-origin"],
        "https://app.example"
    );
}
