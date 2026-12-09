//! The Runners that drain (ADR-0133): no Run is placed on them, and their
//! provider hears of the Drain.

use std::collections::HashMap;

use pdo_extension_api::{DrainReport, RunnerDrain, RunnerId};
use tracing::warn;

use super::RunnerRegistry;

impl RunnerRegistry {
    /// `runner` starts to drain: no Run is placed there any more, until
    /// [`Self::end_drain`] (`for_ever`: until it is lost). Marked before its
    /// Runs are listed, so none lands there in between.
    pub fn start_drain(&self, runner: &RunnerId, for_ever: bool) {
        let mut draining = self.draining_map();
        let sticky = draining.get(runner).copied().unwrap_or(false) || for_ever;
        draining.insert(runner.clone(), sticky);
    }

    /// Tell `runner`'s provider it drains, with the Runs on it
    /// ([`pdo_extension_api::RunnerProvider::runner_draining`]).
    pub fn tell_draining(&self, runner: &RunnerId, drain: &RunnerDrain) {
        if let Some(provider) = &self.provider {
            let told = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                provider.runner_draining(runner, drain)
            }));
            if told.is_err() {
                warn!("the Runner provider panicked hearing that `{runner}` drains");
            }
        }
    }

    /// The Drain of `runner` is over: its provider told, the Runner too (one
    /// that drains on its stop signal stops). A Runner that drains for ever
    /// still takes nothing.
    pub fn end_drain(&self, runner: &RunnerId, report: &DrainReport) {
        {
            let mut draining = self.draining_map();
            if draining.get(runner) == Some(&false) {
                draining.remove(runner);
            }
        }
        if let Some(provider) = &self.provider {
            let told = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                provider.runner_drained(runner, report)
            }));
            if told.is_err() {
                warn!("the Runner provider panicked hearing that `{runner}` is drained");
            }
        }
        if let Some(provided) = self.provided_map().get(runner).cloned() {
            provided.tell_drained();
        }
    }

    /// Whether `runner` drains: no Run is placed there.
    pub fn is_draining(&self, runner: &RunnerId) -> bool {
        self.draining_map().contains_key(runner)
    }

    pub(super) fn draining_map(&self) -> std::sync::MutexGuard<'_, HashMap<RunnerId, bool>> {
        self.draining.lock().unwrap_or_else(|e| e.into_inner())
    }
}
