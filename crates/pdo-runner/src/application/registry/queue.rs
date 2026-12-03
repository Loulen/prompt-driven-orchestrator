//! A Run that waited for a place (API 0.46) goes to the provided Runner its
//! new Affectation names.

use std::path::{Path, PathBuf};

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
