use axum::{
    Json,
    extract::rejection::{JsonRejection, QueryRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use tonic::{Code, Status};

const INTERNAL_MESSAGE: &str = "internal error";

#[derive(Debug)]
pub enum ApiError {
    Rpc(Status),
    Transport {
        status: StatusCode,
        reason: &'static str,
        message: String,
    },
}

#[derive(Serialize)]
struct ErrorEnvelope<'a> {
    error: ErrorBody<'a>,
}

#[derive(Serialize)]
struct ErrorBody<'a> {
    code: u16,
    status: &'static str,
    message: &'a str,
}

impl ApiError {
    pub fn route_not_found() -> Self {
        Self::Rpc(Status::not_found("route not found"))
    }

    pub fn internal() -> Self {
        Self::Rpc(Status::internal(INTERNAL_MESSAGE))
    }
}

impl From<Status> for ApiError {
    fn from(status: Status) -> Self {
        Self::Rpc(status)
    }
}

impl From<JsonRejection> for ApiError {
    fn from(rejection: JsonRejection) -> Self {
        match rejection.status() {
            StatusCode::PAYLOAD_TOO_LARGE => Self::Transport {
                status: StatusCode::PAYLOAD_TOO_LARGE,
                reason: "PAYLOAD_TOO_LARGE",
                message: "request body is too large".to_owned(),
            },
            StatusCode::UNSUPPORTED_MEDIA_TYPE => Self::Transport {
                status: StatusCode::UNSUPPORTED_MEDIA_TYPE,
                reason: "UNSUPPORTED_MEDIA_TYPE",
                message: "expected content-type: application/json".to_owned(),
            },
            _ => Self::Rpc(Status::invalid_argument(rejection.body_text())),
        }
    }
}

impl From<QueryRejection> for ApiError {
    fn from(rejection: QueryRejection) -> Self {
        Self::Rpc(Status::invalid_argument(rejection.body_text()))
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, reason, message) = match &self {
            Self::Rpc(rpc) => {
                let (status, reason) = http_mapping(rpc.code());
                (status, reason, rpc.message())
            }
            Self::Transport {
                status,
                reason,
                message,
            } => (*status, *reason, message.as_str()),
        };
        let envelope = ErrorEnvelope {
            error: ErrorBody {
                code: status.as_u16(),
                status: reason,
                message,
            },
        };
        (status, Json(envelope)).into_response()
    }
}

fn http_mapping(code: Code) -> (StatusCode, &'static str) {
    match code {
        Code::Ok => (StatusCode::OK, "OK"),
        Code::InvalidArgument => (StatusCode::BAD_REQUEST, "INVALID_ARGUMENT"),
        Code::FailedPrecondition => (StatusCode::BAD_REQUEST, "FAILED_PRECONDITION"),
        Code::OutOfRange => (StatusCode::BAD_REQUEST, "OUT_OF_RANGE"),
        Code::Unauthenticated => (StatusCode::UNAUTHORIZED, "UNAUTHENTICATED"),
        Code::PermissionDenied => (StatusCode::FORBIDDEN, "PERMISSION_DENIED"),
        Code::NotFound => (StatusCode::NOT_FOUND, "NOT_FOUND"),
        Code::AlreadyExists => (StatusCode::CONFLICT, "ALREADY_EXISTS"),
        Code::Aborted => (StatusCode::CONFLICT, "ABORTED"),
        Code::ResourceExhausted => (StatusCode::TOO_MANY_REQUESTS, "RESOURCE_EXHAUSTED"),
        Code::Cancelled => (StatusCode::REQUEST_TIMEOUT, "CANCELLED"),
        Code::Unimplemented => (StatusCode::NOT_IMPLEMENTED, "UNIMPLEMENTED"),
        Code::Unavailable => (StatusCode::SERVICE_UNAVAILABLE, "UNAVAILABLE"),
        Code::DeadlineExceeded => (StatusCode::GATEWAY_TIMEOUT, "DEADLINE_EXCEEDED"),
        Code::Unknown => (StatusCode::INTERNAL_SERVER_ERROR, "UNKNOWN"),
        Code::DataLoss => (StatusCode::INTERNAL_SERVER_ERROR, "DATA_LOSS"),
        Code::Internal => (StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_common_grpc_codes_to_http() {
        let cases = [
            (Code::InvalidArgument, StatusCode::BAD_REQUEST),
            (Code::NotFound, StatusCode::NOT_FOUND),
            (Code::AlreadyExists, StatusCode::CONFLICT),
            (Code::Unauthenticated, StatusCode::UNAUTHORIZED),
            (Code::DeadlineExceeded, StatusCode::GATEWAY_TIMEOUT),
            (Code::Internal, StatusCode::INTERNAL_SERVER_ERROR),
        ];

        for (code, expected) in cases {
            assert_eq!(http_mapping(code).0, expected, "{code:?}");
        }
    }

    #[test]
    fn internal_error_hides_details() {
        let response = ApiError::internal().into_response();

        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    }
}
