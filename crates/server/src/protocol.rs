use axum::http::{Request, header::CONTENT_TYPE};

const GRPC_CONTENT_TYPE_PREFIX: &str = "application/grpc";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    Http,
    Grpc,
}

impl Protocol {
    pub fn of<B>(request: &Request<B>) -> Self {
        let is_grpc = request
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.starts_with(GRPC_CONTENT_TYPE_PREFIX));
        if is_grpc { Self::Grpc } else { Self::Http }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Grpc => "grpc",
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn request_with(content_type: Option<&str>) -> Request<()> {
        let builder = Request::builder().uri("/");
        let builder = match content_type {
            Some(value) => builder.header(CONTENT_TYPE, value),
            None => builder,
        };
        builder.body(()).unwrap()
    }

    #[test]
    fn detects_grpc_variants() {
        assert_eq!(
            Protocol::of(&request_with(Some("application/grpc"))),
            Protocol::Grpc
        );
        assert_eq!(
            Protocol::of(&request_with(Some("application/grpc+proto"))),
            Protocol::Grpc
        );
    }

    #[test]
    fn everything_else_is_http() {
        assert_eq!(
            Protocol::of(&request_with(Some("application/json"))),
            Protocol::Http
        );
        assert_eq!(Protocol::of(&request_with(None)), Protocol::Http);
    }
}
