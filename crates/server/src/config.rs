use std::{
    env,
    net::{IpAddr, SocketAddr},
    str::FromStr,
    time::Duration,
};

use axum::http::HeaderValue;
use thiserror::Error;

const DEFAULT_SERVICE_NAME: &str = "notes-server";
const DEFAULT_HOST: &str = "0.0.0.0";
const DEFAULT_PORT: u16 = 8080;
const DEFAULT_ADMIN_PORT: u16 = 9090;
const DEFAULT_DATABASE_URL: &str = "sqlite://notes.db";
const DEFAULT_DATABASE_MAX_CONNECTIONS: u32 = 5;
const DEFAULT_REQUEST_TIMEOUT_SECS: u64 = 15;
const DEFAULT_SHUTDOWN_TIMEOUT_SECS: u64 = 20;
const DEFAULT_MAX_REQUEST_BYTES: usize = 1024 * 1024;
const DEFAULT_TRACE_SAMPLE_RATIO: f64 = 1.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub server: ServerConfig,
    pub database: DatabaseConfig,
    pub telemetry: TelemetryConfig,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ServerConfig {
    pub addr: SocketAddr,
    pub admin_addr: SocketAddr,
    pub request_timeout: Duration,
    pub shutdown_timeout: Duration,
    pub max_request_bytes: usize,
    pub cors_allowed_origins: Vec<HeaderValue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatabaseConfig {
    pub url: String,
    pub max_connections: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    Json,
    Pretty,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TelemetryConfig {
    pub service_name: String,
    pub log_format: LogFormat,
    pub otlp_endpoint: Option<String>,
    pub trace_sample_ratio: f64,
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("{name} has an invalid value {value:?}: expected {expected}")]
pub struct ConfigError {
    name: &'static str,
    value: String,
    expected: &'static str,
}

impl FromStr for LogFormat {
    type Err = ();

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw.to_ascii_lowercase().as_str() {
            "json" => Ok(Self::Json),
            "pretty" => Ok(Self::Pretty),
            _ => Err(()),
        }
    }
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|name| env::var(name).ok())
    }

    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let vars = Vars(&lookup);
        Ok(Self {
            server: server_config(&vars)?,
            database: database_config(&vars)?,
            telemetry: telemetry_config(&vars)?,
        })
    }
}

fn server_config(vars: &Vars<'_>) -> Result<ServerConfig, ConfigError> {
    let host: IpAddr = vars.parse("HOST", DEFAULT_HOST, "an IP address")?;
    let port: u16 = vars.parse("PORT", DEFAULT_PORT, "a port number")?;
    let admin_port: u16 = vars.parse("ADMIN_PORT", DEFAULT_ADMIN_PORT, "a port number")?;
    let request_timeout_secs: u64 =
        vars.positive("REQUEST_TIMEOUT_SECS", DEFAULT_REQUEST_TIMEOUT_SECS)?;
    let shutdown_timeout_secs: u64 =
        vars.positive("SHUTDOWN_TIMEOUT_SECS", DEFAULT_SHUTDOWN_TIMEOUT_SECS)?;
    Ok(ServerConfig {
        addr: SocketAddr::new(host, port),
        admin_addr: SocketAddr::new(host, admin_port),
        request_timeout: Duration::from_secs(request_timeout_secs),
        shutdown_timeout: Duration::from_secs(shutdown_timeout_secs),
        max_request_bytes: vars.positive("MAX_REQUEST_BYTES", DEFAULT_MAX_REQUEST_BYTES)?,
        cors_allowed_origins: cors_origins(vars)?,
    })
}

fn database_config(vars: &Vars<'_>) -> Result<DatabaseConfig, ConfigError> {
    Ok(DatabaseConfig {
        url: vars
            .string("DATABASE_URL")
            .unwrap_or_else(|| DEFAULT_DATABASE_URL.to_owned()),
        max_connections: vars
            .positive("DATABASE_MAX_CONNECTIONS", DEFAULT_DATABASE_MAX_CONNECTIONS)?,
    })
}

fn telemetry_config(vars: &Vars<'_>) -> Result<TelemetryConfig, ConfigError> {
    let trace_sample_ratio: f64 = vars.parse(
        "TRACE_SAMPLE_RATIO",
        DEFAULT_TRACE_SAMPLE_RATIO,
        "a number between 0 and 1",
    )?;
    if !(0.0..=1.0).contains(&trace_sample_ratio) {
        return Err(vars.invalid("TRACE_SAMPLE_RATIO", "a number between 0 and 1"));
    }
    Ok(TelemetryConfig {
        service_name: vars
            .string("SERVICE_NAME")
            .unwrap_or_else(|| DEFAULT_SERVICE_NAME.to_owned()),
        log_format: vars.parse("LOG_FORMAT", "json", "json or pretty")?,
        otlp_endpoint: vars.string("OTEL_EXPORTER_OTLP_ENDPOINT"),
        trace_sample_ratio,
    })
}

fn cors_origins(vars: &Vars<'_>) -> Result<Vec<HeaderValue>, ConfigError> {
    let Some(raw) = vars.string("CORS_ALLOWED_ORIGINS") else {
        return Ok(Vec::new());
    };
    raw.split(',')
        .map(str::trim)
        .filter(|origin| !origin.is_empty())
        .map(|origin| {
            HeaderValue::from_str(origin)
                .map_err(|_| vars.invalid("CORS_ALLOWED_ORIGINS", "comma-separated origins"))
        })
        .collect()
}

struct Vars<'a>(&'a dyn Fn(&str) -> Option<String>);

impl Vars<'_> {
    fn string(&self, name: &str) -> Option<String> {
        (self.0)(name)
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
    }

    fn parse<T: FromStr>(
        &self,
        name: &'static str,
        default: impl ToString,
        expected: &'static str,
    ) -> Result<T, ConfigError> {
        let value = self.string(name).unwrap_or_else(|| default.to_string());
        value.parse().map_err(|_| ConfigError {
            name,
            value,
            expected,
        })
    }

    fn positive<T: FromStr + PartialOrd + Default + ToString>(
        &self,
        name: &'static str,
        default: T,
    ) -> Result<T, ConfigError> {
        let value: T = self.parse(name, default, "a positive integer")?;
        if value <= T::default() {
            return Err(self.invalid(name, "a positive integer"));
        }
        Ok(value)
    }

    fn invalid(&self, name: &'static str, expected: &'static str) -> ConfigError {
        ConfigError {
            name,
            value: self.string(name).unwrap_or_default(),
            expected,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn config_from(pairs: &[(&str, &str)]) -> Result<Config, ConfigError> {
        let vars: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        Config::from_lookup(|name| vars.get(name).cloned())
    }

    #[test]
    fn uses_defaults_when_unset() {
        let config = config_from(&[]).unwrap();

        assert_eq!(config.server.addr, "0.0.0.0:8080".parse().unwrap());
        assert_eq!(config.server.admin_addr, "0.0.0.0:9090".parse().unwrap());
        assert_eq!(config.server.request_timeout, Duration::from_secs(15));
        assert_eq!(config.server.max_request_bytes, DEFAULT_MAX_REQUEST_BYTES);
        assert!(config.server.cors_allowed_origins.is_empty());
        assert_eq!(config.database.url, DEFAULT_DATABASE_URL);
        assert_eq!(config.telemetry.log_format, LogFormat::Json);
        assert_eq!(config.telemetry.otlp_endpoint, None);
    }

    #[test]
    fn reads_overrides() {
        let config = config_from(&[
            ("HOST", "127.0.0.1"),
            ("PORT", "9000"),
            ("ADMIN_PORT", "9001"),
            ("DATABASE_URL", "sqlite::memory:"),
            ("DATABASE_MAX_CONNECTIONS", "2"),
            ("LOG_FORMAT", "Pretty"),
            ("OTEL_EXPORTER_OTLP_ENDPOINT", "http://collector:4318"),
            ("TRACE_SAMPLE_RATIO", "0.25"),
            (
                "CORS_ALLOWED_ORIGINS",
                "https://a.example, https://b.example",
            ),
        ])
        .unwrap();

        assert_eq!(config.server.addr, "127.0.0.1:9000".parse().unwrap());
        assert_eq!(config.server.admin_addr, "127.0.0.1:9001".parse().unwrap());
        assert_eq!(config.database.max_connections, 2);
        assert_eq!(config.telemetry.log_format, LogFormat::Pretty);
        assert_eq!(
            config.telemetry.otlp_endpoint.as_deref(),
            Some("http://collector:4318")
        );
        assert!((config.telemetry.trace_sample_ratio - 0.25).abs() < f64::EPSILON);
        assert_eq!(config.server.cors_allowed_origins.len(), 2);
    }

    #[test]
    fn blank_values_fall_back_to_defaults() {
        let config = config_from(&[("PORT", "  "), ("OTEL_EXPORTER_OTLP_ENDPOINT", "")]).unwrap();

        assert_eq!(config.server.addr.port(), DEFAULT_PORT);
        assert_eq!(config.telemetry.otlp_endpoint, None);
    }

    #[test]
    fn rejects_bad_port_with_clear_message() {
        let err = config_from(&[("PORT", "eighty")]).unwrap_err();

        assert_eq!(
            err.to_string(),
            "PORT has an invalid value \"eighty\": expected a port number"
        );
    }

    #[test]
    fn rejects_non_positive_numbers() {
        assert!(config_from(&[("DATABASE_MAX_CONNECTIONS", "0")]).is_err());
        assert!(config_from(&[("REQUEST_TIMEOUT_SECS", "0")]).is_err());
        assert!(config_from(&[("MAX_REQUEST_BYTES", "0")]).is_err());
    }

    #[test]
    fn rejects_out_of_range_sample_ratio() {
        let err = config_from(&[("TRACE_SAMPLE_RATIO", "1.5")]).unwrap_err();

        assert_eq!(err.name, "TRACE_SAMPLE_RATIO");
    }

    #[test]
    fn rejects_unknown_log_format() {
        assert!(config_from(&[("LOG_FORMAT", "xml")]).is_err());
    }
}
