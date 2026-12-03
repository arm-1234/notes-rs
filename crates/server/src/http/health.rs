use std::time::Duration;

use axum::{Json, extract::State, http::StatusCode};
use serde_json::{Value, json};
use sqlx::SqlitePool;

use crate::lifecycle::Lifecycle;

const DATABASE_PING_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub struct ProbeState {
    pub pool: SqlitePool,
    pub lifecycle: Lifecycle,
}

pub async fn live() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}

pub async fn ready(State(state): State<ProbeState>) -> (StatusCode, Json<Value>) {
    if state.lifecycle.is_draining() {
        return not_ready("draining");
    }
    let ping = tokio::time::timeout(
        DATABASE_PING_TIMEOUT,
        sqlx::query("SELECT 1").execute(&state.pool),
    )
    .await;
    match ping {
        Ok(Ok(_)) => (StatusCode::OK, Json(json!({ "status": "ok" }))),
        Ok(Err(err)) => {
            tracing::warn!(error = %err, "readiness check: database unreachable");
            not_ready("database unavailable")
        }
        Err(_) => {
            tracing::warn!("readiness check: database ping timed out");
            not_ready("database timeout")
        }
    }
}

fn not_ready(reason: &str) -> (StatusCode, Json<Value>) {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(json!({ "status": "unavailable", "reason": reason })),
    )
}
