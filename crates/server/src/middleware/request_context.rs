use std::time::{Duration, Instant};

use axum::{
    extract::{MatchedPath, Request},
    http::{HeaderName, HeaderValue},
    middleware::Next,
    response::Response,
};
use tonic::Code;
use tracing::{Instrument, Span, field::Empty};
use tracing_opentelemetry::OpenTelemetrySpanExt;
use uuid::Uuid;

use crate::{
    protocol::Protocol,
    telemetry::{
        metrics::{self, RequestLabels},
        propagation,
    },
};

pub const REQUEST_ID_HEADER: HeaderName = HeaderName::from_static("x-request-id");
const GRPC_STATUS_HEADER: &str = "grpc-status";
const MAX_REQUEST_ID_LEN: usize = 128;
const UNMATCHED_ROUTE: &str = "unmatched";
const PROBE_ROUTES: &[&str] = &["/livez", "/readyz"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Severity {
    Success,
    ClientError,
    ServerError,
}

struct Outcome {
    status: String,
    severity: Severity,
    unmatched: bool,
}

pub async fn request_context(mut request: Request, next: Next) -> Response {
    let started = Instant::now();
    let protocol = Protocol::of(&request);
    let request_id = incoming_request_id(&request).unwrap_or_else(new_request_id);
    let method = request.method().as_str().to_owned();
    let route = route_of(&request, protocol);

    let span = request_span(protocol, &method, &route, &request_id);
    if let Err(err) = span.set_parent(propagation::extract_parent(request.headers())) {
        tracing::debug!(error = %err, "could not attach remote trace context");
    }
    if let Some(trace_id) = propagation::trace_id(&span) {
        span.record("trace_id", trace_id);
    }

    request
        .headers_mut()
        .insert(REQUEST_ID_HEADER, request_id.clone());
    let mut response = next.run(request).instrument(span.clone()).await;
    let elapsed = started.elapsed();

    let outcome = outcome_of(protocol, &response);
    let route = if outcome.unmatched {
        UNMATCHED_ROUTE.to_owned()
    } else {
        route
    };
    log_completion(&span, &outcome, &route, elapsed);
    metrics::record_request(
        &RequestLabels {
            protocol: protocol.as_str(),
            method: &method,
            route: &route,
            status: &outcome.status,
        },
        elapsed,
    );

    response.headers_mut().insert(REQUEST_ID_HEADER, request_id);
    response
}

fn request_span(protocol: Protocol, method: &str, route: &str, request_id: &HeaderValue) -> Span {
    let span_name = match protocol {
        Protocol::Http => format!("{method} {route}"),
        Protocol::Grpc => route.trim_start_matches('/').to_owned(),
    };
    tracing::info_span!(
        "request",
        otel.name = %span_name,
        otel.kind = "server",
        otel.status_code = Empty,
        protocol = protocol.as_str(),
        http.request.method = %method,
        http.route = %route,
        request_id = request_id.to_str().unwrap_or_default(),
        trace_id = Empty,
        status = Empty,
        latency_ms = Empty,
    )
}

fn incoming_request_id(request: &Request) -> Option<HeaderValue> {
    request
        .headers()
        .get(REQUEST_ID_HEADER)
        .filter(|value| {
            value
                .to_str()
                .is_ok_and(|id| !id.is_empty() && id.len() <= MAX_REQUEST_ID_LEN)
        })
        .cloned()
}

fn new_request_id() -> HeaderValue {
    HeaderValue::from_str(&Uuid::now_v7().to_string())
        .unwrap_or_else(|_| HeaderValue::from_static("invalid"))
}

fn route_of(request: &Request, protocol: Protocol) -> String {
    match protocol {
        Protocol::Grpc => request.uri().path().to_owned(),
        Protocol::Http => request.extensions().get::<MatchedPath>().map_or_else(
            || UNMATCHED_ROUTE.to_owned(),
            |path| path.as_str().to_owned(),
        ),
    }
}

fn outcome_of(protocol: Protocol, response: &Response) -> Outcome {
    match protocol {
        Protocol::Http => {
            let status = response.status();
            let severity = if status.is_server_error() {
                Severity::ServerError
            } else if status.is_client_error() {
                Severity::ClientError
            } else {
                Severity::Success
            };
            Outcome {
                status: status.as_u16().to_string(),
                severity,
                unmatched: false,
            }
        }
        Protocol::Grpc => {
            let code = grpc_code(response);
            Outcome {
                status: format!("{code:?}"),
                severity: grpc_severity(code),
                unmatched: code == Code::Unimplemented,
            }
        }
    }
}

fn grpc_code(response: &Response) -> Code {
    let header_code = response
        .headers()
        .get(GRPC_STATUS_HEADER)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<i32>().ok())
        .map(Code::from_i32);
    match header_code {
        Some(code) => code,
        None if response.status().is_success() => Code::Ok,
        None => Code::Internal,
    }
}

fn grpc_severity(code: Code) -> Severity {
    match code {
        Code::Ok => Severity::Success,
        Code::Internal
        | Code::Unknown
        | Code::DataLoss
        | Code::Unavailable
        | Code::DeadlineExceeded => Severity::ServerError,
        _ => Severity::ClientError,
    }
}

fn log_completion(span: &Span, outcome: &Outcome, route: &str, elapsed: Duration) {
    let latency_ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
    span.record("status", outcome.status.as_str());
    span.record("latency_ms", latency_ms);
    if outcome.severity == Severity::ServerError {
        span.record("otel.status_code", "ERROR");
    }

    let _entered = span.enter();
    let status = outcome.status.as_str();
    match outcome.severity {
        Severity::Success if PROBE_ROUTES.contains(&route) => {
            tracing::debug!(status, latency_ms, "request completed");
        }
        Severity::Success => tracing::info!(status, latency_ms, "request completed"),
        Severity::ClientError => tracing::warn!(status, latency_ms, "request rejected"),
        Severity::ServerError => tracing::error!(status, latency_ms, "request failed"),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use axum::{body::Body, http::StatusCode};

    use super::*;

    fn response_with(status: StatusCode, grpc_status: Option<&str>) -> Response {
        let builder = Response::builder().status(status);
        let builder = match grpc_status {
            Some(code) => builder.header(GRPC_STATUS_HEADER, code),
            None => builder,
        };
        builder.body(Body::empty()).unwrap()
    }

    #[test]
    fn http_outcome_classifies_by_status_class() {
        let ok = outcome_of(Protocol::Http, &response_with(StatusCode::OK, None));
        let bad = outcome_of(Protocol::Http, &response_with(StatusCode::NOT_FOUND, None));
        let failed = outcome_of(
            Protocol::Http,
            &response_with(StatusCode::BAD_GATEWAY, None),
        );

        assert_eq!(
            (ok.status.as_str(), ok.severity),
            ("200", Severity::Success)
        );
        assert_eq!(bad.severity, Severity::ClientError);
        assert_eq!(failed.severity, Severity::ServerError);
    }

    #[test]
    fn grpc_outcome_reads_grpc_status_header() {
        let not_found = outcome_of(Protocol::Grpc, &response_with(StatusCode::OK, Some("5")));
        let internal = outcome_of(Protocol::Grpc, &response_with(StatusCode::OK, Some("13")));
        let success = outcome_of(Protocol::Grpc, &response_with(StatusCode::OK, None));

        assert_eq!(not_found.status, "NotFound");
        assert_eq!(not_found.severity, Severity::ClientError);
        assert_eq!(internal.severity, Severity::ServerError);
        assert_eq!(success.status, "Ok");
    }

    #[test]
    fn unknown_grpc_method_is_labelled_unmatched() {
        let outcome = outcome_of(Protocol::Grpc, &response_with(StatusCode::OK, Some("12")));

        assert!(outcome.unmatched);
    }

    #[test]
    fn non_success_without_grpc_status_is_internal() {
        let outcome = outcome_of(
            Protocol::Grpc,
            &response_with(StatusCode::INTERNAL_SERVER_ERROR, None),
        );

        assert_eq!(outcome.status, "Internal");
    }
}
