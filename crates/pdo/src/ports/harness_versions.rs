//! The versions of the harnesses an extension reads through its `Host`: those
//! of the daemon's machine (the settings context's catalogues) and those each
//! provided Runner declared (the Runs' Runners).

use pdo_extension_api::{HarnessVersions, HarnessVersionsRead};
use pdo_kernel::extension_host::HarnessVersionSource;
use pdo_run::Runs;
use pdo_settings::Settings;

use super::Late;

/// The settings and the run contexts, as what reads the versions. Late and
/// weak: the extensions must not keep a context alive past the daemon. The
/// read runs on the daemon's runtime (`runtime`), so an extension may await
/// it from a runtime of its own.
pub(crate) struct DaemonHarnessVersions {
    pub(crate) settings: Late<Settings>,
    pub(crate) runs: Late<Runs>,
    pub(crate) runtime: Option<tokio::runtime::Handle>,
}

impl HarnessVersionSource for DaemonHarnessVersions {
    /// Both, read now; none once the daemon is stopping.
    fn read(&self) -> HarnessVersionsRead {
        let (Ok(settings), Ok(runs)) = (self.settings.get(), self.runs.get()) else {
            return Box::pin(std::future::ready(HarnessVersions::default()));
        };
        let read = async move {
            let runners = runs.runners().provided_harness_versions();
            HarnessVersions::new(settings.harness_versions().await, runners)
        };
        match &self.runtime {
            Some(runtime) => {
                let task = runtime.spawn(read);
                Box::pin(async move { task.await.unwrap_or_default() })
            }
            None => Box::pin(read),
        }
    }
}
