pub mod metrics;
pub mod propagation;

use opentelemetry::{KeyValue, global, trace::TracerProvider as _};
use opentelemetry_otlp::{SpanExporter, WithExportConfig};
use opentelemetry_sdk::{
    Resource,
    propagation::TraceContextPropagator,
    trace::{Sampler, SdkTracerProvider},
};
use thiserror::Error;
use tracing_subscriber::{EnvFilter, fmt, layer::SubscriberExt, util::SubscriberInitExt};

use crate::config::{LogFormat, TelemetryConfig};

const DEFAULT_LOG_FILTER: &str = "info,sqlx=warn,h2=warn,hyper=warn,tower=warn";
const OTLP_TRACES_PATH: &str = "/v1/traces";

#[derive(Debug, Error)]
pub enum TelemetryError {
    #[error("could not build OTLP span exporter: {0}")]
    Exporter(#[from] opentelemetry_otlp::ExporterBuildError),
    #[error("could not install log subscriber: {0}")]
    Subscriber(#[from] tracing_subscriber::util::TryInitError),
    #[error("could not install metrics recorder: {0}")]
    Metrics(String),
}

pub struct Telemetry {
    tracer_provider: SdkTracerProvider,
}

impl Telemetry {
    pub fn init(config: &TelemetryConfig) -> Result<Self, TelemetryError> {
        global::set_text_map_propagator(TraceContextPropagator::new());
        let tracer_provider = tracer_provider(config)?;
        global::set_tracer_provider(tracer_provider.clone());

        let tracer = tracer_provider.tracer(config.service_name.clone());
        let filter = EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| EnvFilter::new(DEFAULT_LOG_FILTER));
        let registry = tracing_subscriber::registry()
            .with(filter)
            .with(tracing_opentelemetry::layer().with_tracer(tracer));

        match config.log_format {
            LogFormat::Json => registry
                .with(
                    fmt::layer()
                        .json()
                        .flatten_event(true)
                        .with_current_span(true)
                        .with_span_list(false),
                )
                .try_init()?,
            LogFormat::Pretty => registry.with(fmt::layer()).try_init()?,
        }

        tracing::info!(
            service = %config.service_name,
            otlp_endpoint = config.otlp_endpoint.as_deref().unwrap_or("disabled"),
            sample_ratio = config.trace_sample_ratio,
            "telemetry initialised"
        );
        Ok(Self { tracer_provider })
    }

    pub fn shutdown(self) {
        if let Err(err) = self.tracer_provider.shutdown() {
            tracing::warn!(error = %err, "could not flush traces on shutdown");
        }
    }
}

fn tracer_provider(config: &TelemetryConfig) -> Result<SdkTracerProvider, TelemetryError> {
    let resource = Resource::builder()
        .with_service_name(config.service_name.clone())
        .with_attribute(KeyValue::new("service.version", env!("CARGO_PKG_VERSION")))
        .build();
    let sampler = Sampler::ParentBased(Box::new(Sampler::TraceIdRatioBased(
        config.trace_sample_ratio,
    )));
    let builder = SdkTracerProvider::builder()
        .with_resource(resource)
        .with_sampler(sampler);

    let Some(endpoint) = config.otlp_endpoint.as_deref() else {
        return Ok(builder.build());
    };
    let exporter = SpanExporter::builder()
        .with_http()
        .with_endpoint(traces_endpoint(endpoint))
        .build()?;
    Ok(builder.with_batch_exporter(exporter).build())
}

fn traces_endpoint(base: &str) -> String {
    format!("{}{OTLP_TRACES_PATH}", base.trim_end_matches('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traces_endpoint_appends_signal_path_once() {
        assert_eq!(
            traces_endpoint("http://collector:4318"),
            "http://collector:4318/v1/traces"
        );
        assert_eq!(
            traces_endpoint("http://collector:4318/"),
            "http://collector:4318/v1/traces"
        );
    }
}
