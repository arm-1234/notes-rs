#![allow(clippy::unwrap_used, dead_code)]

use std::net::SocketAddr;

use metrics_exporter_prometheus::PrometheusHandle;
use notes_api::notes::v1::notes_service_client::NotesServiceClient;
use notes_server::{Config, ServerConfig, build_app, lifecycle::Lifecycle, telemetry};
use reqwest::StatusCode;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tonic::transport::Channel;

pub const NOTES_SERVICE: &str = "notes.v1.NotesService";

pub struct TestServer {
    pub addr: SocketAddr,
    pub http: reqwest::Client,
    pub lifecycle: Lifecycle,
    pub metrics: PrometheusHandle,
}

pub fn default_server_config() -> ServerConfig {
    Config::from_lookup(|_| None).unwrap().server
}

impl TestServer {
    pub async fn start() -> Self {
        Self::start_with(default_server_config()).await
    }

    pub async fn start_with(config: ServerConfig) -> Self {
        let metrics = telemetry::metrics::install().unwrap();
        let pool = notes_data::connect("sqlite::memory:", 1).await.unwrap();
        let app = build_app(pool, &config).await.unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app.router).await.unwrap() });
        Self {
            addr,
            http: reqwest::Client::new(),
            lifecycle: app.lifecycle,
            metrics,
        }
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.addr)
    }

    pub async fn channel(&self) -> Channel {
        Channel::from_shared(self.url(""))
            .unwrap()
            .connect()
            .await
            .unwrap()
    }

    pub async fn grpc(&self) -> NotesServiceClient<Channel> {
        NotesServiceClient::new(self.channel().await)
    }

    pub async fn post_note(&self, title: &str) -> Value {
        let response = self
            .http
            .post(self.url("/v1/notes"))
            .json(&json!({ "title": title, "body": "from http" }))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        response.json().await.unwrap()
    }
}
