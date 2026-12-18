//! Where the app of a mount de port runs: on the machine of the Run that
//! mounted it, resolved at each connection. A Run on a provided Runner is
//! reached over the link that Runner opened (the port stream of the runner
//! contract); a Run on the embedded Runner, or a mount made outside any Run,
//! on the daemon's own loopback.

use std::sync::Arc;

use pdo_platform::adapters::loopback_dialer::LoopbackDialer;
use pdo_platform::application::ports::{BoxFuture, DialError, PortDialer, PortStream};
use pdo_platform::domain::page_mount::PageMount;
use pdo_platform::domain::port_proxy::DialCause;
use pdo_run::Runs;
use pdo_runner::application::registry::PortRefused;

pub(crate) struct RunPortDialer {
    pub(crate) runs: Arc<Runs>,
    pub(crate) loopback: LoopbackDialer,
}

impl PortDialer for RunPortDialer {
    fn dial<'a>(
        &'a self,
        mount: &'a PageMount,
        port: u16,
    ) -> BoxFuture<'a, Result<Box<dyn PortStream>, DialError>> {
        Box::pin(async move {
            let Some(run_id) = &mount.run_id else {
                return self.loopback.dial(mount, port).await;
            };
            match self.runs.runners().open_port(run_id, port).await {
                None => self.loopback.dial(mount, port).await,
                Some(Ok(connection)) => Ok(Box::new(connection) as Box<dyn PortStream>),
                Some(Err(refused)) => Err(dial_error(port, &refused)),
            }
        })
    }
}

/// What the 502 of a port of a Runner says.
fn dial_error(port: u16, refused: &PortRefused) -> DialError {
    let (cause, reason) = match refused {
        PortRefused::Disconnected { reason, .. } => (DialCause::RunnerDisconnected, reason.clone()),
        PortRefused::TooOld { .. } => (DialCause::RunnerTooOld, refused.to_string()),
        PortRefused::Refused { reason, .. } => (DialCause::NothingListens, reason.clone()),
    };
    DialError {
        cause,
        port,
        machine: format!("Runner `{}`", refused.runner()),
        reason,
    }
}
