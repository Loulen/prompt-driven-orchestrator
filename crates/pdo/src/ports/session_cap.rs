//! The effective session cap an extension reads through its `Host`: the one
//! the admission applies, resolved fresh at each read.

use pdo_extension_api::SessionCapRead;
use pdo_kernel::extension_host::SessionCaps;
use pdo_run::Runs;

use super::Late;

/// The run context, as what resolves the extensions' session cap. Late and
/// weak: the extensions must not keep the run context alive past the daemon.
/// The read runs on the daemon's runtime (`runtime`), so an extension may
/// await it from a runtime of its own: the connection of the store it takes
/// goes back to the daemon's pool at once.
pub(crate) struct RunsSessionCap {
    pub(crate) runs: Late<Runs>,
    pub(crate) runtime: Option<tokio::runtime::Handle>,
}

impl SessionCaps for RunsSessionCap {
    /// `stored → env → default`, as the admission resolves it; `None` once
    /// the daemon is stopping.
    fn effective(&self) -> SessionCapRead {
        let Ok(runs) = self.runs.get() else {
            return Box::pin(std::future::ready(None));
        };
        let read = async move {
            let stored = pdo_run::application::settings::stored_session_cap(&runs).await;
            let cap = pdo_run::adapters::env::configured_cap_with(stored);
            Some(u32::try_from(cap).unwrap_or(u32::MAX))
        };
        match &self.runtime {
            Some(runtime) => {
                let task = runtime.spawn(read);
                Box::pin(async move { task.await.ok().flatten() })
            }
            None => Box::pin(read),
        }
    }
}
