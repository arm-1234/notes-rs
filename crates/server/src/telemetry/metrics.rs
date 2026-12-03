use std::{sync::Mutex, time::Duration};

use metrics_exporter_prometheus::{Matcher, PrometheusBuilder, PrometheusHandle};

use super::TelemetryError;

pub const REQUESTS_TOTAL: &str = "server_requests_total";
pub const REQUEST_DURATION_SECONDS: &str = "server_request_duration_seconds";
const LATENCY_BUCKETS_SECONDS: &[f64] = &[
    0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0,
];

static HANDLE: Mutex<Option<PrometheusHandle>> = Mutex::new(None);

pub struct RequestLabels<'a> {
    pub protocol: &'static str,
    pub method: &'a str,
    pub route: &'a str,
    pub status: &'a str,
}

pub fn install() -> Result<PrometheusHandle, TelemetryError> {
    let mut slot = HANDLE
        .lock()
        .map_err(|_| TelemetryError::Metrics("metrics registry lock poisoned".to_owned()))?;
    if let Some(handle) = slot.as_ref() {
        return Ok(handle.clone());
    }
    let recorder = PrometheusBuilder::new()
        .set_buckets_for_metric(
            Matcher::Full(REQUEST_DURATION_SECONDS.to_owned()),
            LATENCY_BUCKETS_SECONDS,
        )
        .map_err(|err| TelemetryError::Metrics(err.to_string()))?
        .build_recorder();
    let handle = recorder.handle();
    metrics::set_global_recorder(recorder)
        .map_err(|err| TelemetryError::Metrics(err.to_string()))?;
    *slot = Some(handle.clone());
    Ok(handle)
}

pub fn record_request(labels: &RequestLabels<'_>, elapsed: Duration) {
    let pairs = [
        ("protocol", labels.protocol.to_owned()),
        ("method", labels.method.to_owned()),
        ("route", labels.route.to_owned()),
        ("status", labels.status.to_owned()),
    ];
    metrics::counter!(REQUESTS_TOTAL, &pairs).increment(1);
    metrics::histogram!(REQUEST_DURATION_SECONDS, &pairs).record(elapsed.as_secs_f64());
}
