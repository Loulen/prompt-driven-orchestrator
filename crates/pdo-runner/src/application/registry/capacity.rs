//! The Capacité of the provided Runners, as their provider gives it
//! ([`RunnerProvider::capacity`](pdo_extension_api::RunnerProvider::capacity)):
//! the status bar shows it instead of the sessions of the daemon's machine.

use pdo_extension_api::RunnerCapacity;

use super::RunnerRegistry;

impl RunnerRegistry {
    /// What the provider says of its Runners' Capacité; `None` without a
    /// provider, when it says nothing, and when it panics (with a warning).
    pub fn capacity(&self) -> Option<RunnerCapacity> {
        // As for an Affectation: a provider without a connector provides nothing.
        self.connector.as_ref()?;
        let provider = self.provider.as_ref()?;
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| provider.capacity()))
            .unwrap_or_else(|_| {
                tracing::warn!("the Runner provider panicked giving its capacity: none shown");
                None
            })
    }
}
