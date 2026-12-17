//! A Run that waited for a place (API 0.46) goes to the provided Runner its
//! new Affectation names.

use std::path::{Path, PathBuf};

use pdo_extension_api::RunnerId;

use super::RunnerRegistry;

impl RunnerRegistry {
    /// A Run that waited for a place now goes to `runner` (its Affectation
    /// recorded by [`Self::assign`]): its branch pushed and cloned there
    /// ([`ProvidedRunner::take_waiting`]). `Err` says why it could not; the
    /// caller abandons it ([`Self::abandon_creation`]).
    pub fn take_waiting(
        &self,
        run_id: &str,
        daemon_root: &Path,
        secondaries: &[(PathBuf, PathBuf, String)],
    ) -> anyhow::Result<()> {
        let provided = self
            .provided_for(run_id)
            .ok_or_else(|| anyhow::anyhow!("run {run_id} is on no provided Runner"))?;
        provided.take_waiting(run_id, daemon_root, secondaries)
    }
}

impl RunnerRegistry {
    /// A Run en préparation (CORE-441) whose daemon restarted: it is assigned
    /// to `runner` again, `actor` running it (its git credentials), before
    /// its preparation resumes with [`Self::take_waiting`].
    pub fn resume_preparation(
        &self,
        run_id: &str,
        runner: &RunnerId,
        actor: Option<pdo_extension_api::Actor>,
    ) {
        if let Some(provided) = self.fresh(runner) {
            provided.adopt(run_id, actor);
        }
        self.record(run_id, Some(runner.clone()));
    }
}

impl RunnerRegistry {
    /// Why the waiting Run `run_id` waits, as its provider tells `reader`
    /// ([`RunnerProvider::wait_reason`](pdo_extension_api::RunnerProvider::wait_reason)).
    /// `None` without a provider, when it has nothing to say, or when it
    /// panics (with a warning).
    pub fn wait_reason(
        &self,
        run_id: &str,
        reader: Option<&pdo_extension_api::Actor>,
    ) -> Option<pdo_extension_api::WaitReason> {
        let provider = self.provider.as_ref()?;
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            provider.wait_reason(run_id, reader)
        }))
        .unwrap_or_else(|_| {
            tracing::warn!("the Runner provider panicked saying why run {run_id} waits");
            None
        })
    }
}
