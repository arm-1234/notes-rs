use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use notes_api::notes::v1::notes_service_server::NotesServiceServer;
use notes_service::NoteService;
use tokio::signal;
use tonic_health::{ServingStatus, server::HealthReporter};

const OVERALL_SERVICE: &str = "";

#[derive(Clone)]
pub struct Lifecycle {
    draining: Arc<AtomicBool>,
    health: HealthReporter,
}

impl Lifecycle {
    pub fn new(health: HealthReporter) -> Self {
        Self {
            draining: Arc::new(AtomicBool::new(false)),
            health,
        }
    }

    pub fn is_draining(&self) -> bool {
        self.draining.load(Ordering::Acquire)
    }

    pub async fn begin_shutdown(&self) {
        self.draining.store(true, Ordering::Release);
        self.health
            .set_not_serving::<NotesServiceServer<NoteService>>()
            .await;
        self.health
            .set_service_status(OVERALL_SERVICE, ServingStatus::NotServing)
            .await;
        tracing::info!("readiness withdrawn; draining in-flight requests");
    }
}

pub async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(err) = signal::ctrl_c().await {
            tracing::error!(error = %err, "could not listen for ctrl-c");
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match signal::unix::signal(signal::unix::SignalKind::terminate()) {
            Ok(mut stream) => {
                stream.recv().await;
            }
            Err(err) => tracing::error!(error = %err, "could not listen for SIGTERM"),
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    tracing::info!("shutdown signal received");
}
