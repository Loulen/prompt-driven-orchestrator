//! The effective session cap an extension reads through its `Host`: the one
//! the admission applies, resolved fresh at each read.

use pdo_extension_api::SessionCapRead;
use pdo_kernel::extension_host::SessionCaps;
use pdo_run::Runs;

use super::Late;

/// The run context, as what resolves the extensions' session cap. Late and
/// weak: the extensions must not keep the run context alive past the daemon.
pub(crate) struct RunsSessionCap(pub(crate) Late<Runs>);

impl SessionCaps for RunsSessionCap {
    /// `stored → env → default`, as the admission resolves it; `None` once
    /// the daemon is stopping.
    fn effective(&self) -> SessionCapRead {
        let Ok(runs) = self.0.get() else {
            return Box::pin(std::future::ready(None));
        };
        Box::pin(async move {
            let stored = pdo_run::application::settings::stored_session_cap(&runs).await;
            let cap = pdo_run::adapters::env::configured_cap_with(stored);
            Some(u32::try_from(cap).unwrap_or(u32::MAX))
        })
    }
}
