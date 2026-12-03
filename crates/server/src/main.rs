use std::{future::IntoFuture, process::ExitCode};

use notes_server::{
    Config, admin, build_app,
    lifecycle::shutdown_signal,
    telemetry::{self, Telemetry},
};
use tokio::{net::TcpListener, runtime::Runtime};
use tokio_util::sync::CancellationToken;

type BoxError = Box<dyn std::error::Error + Send + Sync>;

fn main() -> ExitCode {
    let config = match Config::from_env() {
        Ok(config) => config,
        Err(err) => return fail_before_logging(&err),
    };
    let telemetry = match Telemetry::init(&config.telemetry) {
        Ok(telemetry) => telemetry,
        Err(err) => return fail_before_logging(&err),
    };

    let result = Runtime::new()
        .map_err(BoxError::from)
        .and_then(|runtime| runtime.block_on(run(config)));
    let exit = match result {
        Ok(()) => {
            tracing::info!("server stopped cleanly");
            ExitCode::SUCCESS
        }
        Err(err) => {
            tracing::error!(error = %err, "server stopped with an error");
            ExitCode::FAILURE
        }
    };
    telemetry.shutdown();
    exit
}

async fn run(config: Config) -> Result<(), BoxError> {
    let metrics_handle = telemetry::metrics::install()?;
    let pool = notes_data::connect(&config.database.url, config.database.max_connections).await?;
    let app = build_app(pool.clone(), &config.server).await?;
    let api_listener = TcpListener::bind(config.server.addr).await?;
    let admin_listener = TcpListener::bind(config.server.admin_addr).await?;
    tracing::info!(
        api_addr = %api_listener.local_addr()?,
        admin_addr = %admin_listener.local_addr()?,
        version = env!("CARGO_PKG_VERSION"),
        "serving gRPC + HTTP on api_addr, metrics on admin_addr"
    );

    let shutdown = CancellationToken::new();
    let upkeep = admin::spawn_metrics_upkeep(metrics_handle.clone(), shutdown.clone());
    let api = axum::serve(api_listener, app.router)
        .with_graceful_shutdown(shutdown.clone().cancelled_owned())
        .into_future();
    let admin = axum::serve(admin_listener, admin::router(metrics_handle))
        .with_graceful_shutdown(shutdown.clone().cancelled_owned())
        .into_future();
    let mut servers = tokio::spawn(async move { tokio::try_join!(api, admin) });

    tokio::select! {
        joined = &mut servers => {
            shutdown.cancel();
            joined??;
            return Err("server exited before a shutdown signal".into());
        }
        () = shutdown_signal() => {}
    }

    app.lifecycle.begin_shutdown().await;
    shutdown.cancel();
    match tokio::time::timeout(config.server.shutdown_timeout, servers).await {
        Ok(joined) => {
            joined??;
        }
        Err(_) => tracing::warn!(
            timeout_secs = config.server.shutdown_timeout.as_secs(),
            "shutdown timeout elapsed; abandoning in-flight requests"
        ),
    }
    upkeep.abort();
    pool.close().await;
    Ok(())
}

#[allow(clippy::print_stderr)]
fn fail_before_logging(err: &dyn std::error::Error) -> ExitCode {
    eprintln!("startup failed: {err}");
    ExitCode::FAILURE
}
