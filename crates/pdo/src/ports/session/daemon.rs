//! The daemon-wide facts the session context reads: the status bar's gauges.

use pdo_session::application::ports::{BoxFuture, DaemonGauges};

use super::RunSide;

impl DaemonGauges for RunSide {
    fn live_sessions(&self) -> BoxFuture<'_, usize> {
        Box::pin(async move {
            match self.runs.get() {
                Ok(runs) => {
                    pdo_run::application::admission_count::count_global_live_sessions(&runs).await
                }
                Err(_) => 0,
            }
        })
    }

    fn session_cap(&self) -> BoxFuture<'_, usize> {
        Box::pin(async move {
            let stored = match self.runs.get() {
                Ok(runs) => pdo_run::application::settings::stored_session_cap(&runs).await,
                Err(_) => None,
            };
            pdo_run::adapters::env::configured_cap_with(stored)
        })
    }

    fn service_health(&self) -> serde_json::Value {
        self.platform
            .get()
            .ok()
            .and_then(|platform| serde_json::to_value(platform.service_health()).ok())
            .unwrap_or(serde_json::Value::Null)
    }

    fn runner_capacity(&self) -> Option<pdo_extension_api::RunnerCapacity> {
        self.runs.get().ok()?.runners().capacity()
    }
}
