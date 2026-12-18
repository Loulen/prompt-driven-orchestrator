//! The port of a mount de port, on the Runner of its Run (revision 7): the
//! registry resolves that Runner at each connection, so a Run set aside and
//! taken up again on another Runner keeps its mount.

use super::RunnerRegistry;

/// One connection to the app, as the daemon's proxy reads and writes it.
pub type PortConnection = tokio::io::DuplexStream;

/// Why a port of a Runner cannot be reached: what its 502 says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PortRefused {
    /// The Runner is not linked to the daemon (cut, lost, out of reach).
    Disconnected { runner: String, reason: String },
    /// The Runner runs a `pdo` without port streams: it must be updated.
    TooOld { runner: String, revision: u32 },
    /// The Runner could not connect: nothing listens on that port there.
    Refused { runner: String, reason: String },
}

impl PortRefused {
    /// How people read the Runner.
    pub fn runner(&self) -> &str {
        match self {
            PortRefused::Disconnected { runner, .. }
            | PortRefused::TooOld { runner, .. }
            | PortRefused::Refused { runner, .. } => runner,
        }
    }
}

impl std::fmt::Display for PortRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PortRefused::Disconnected { runner, reason } => {
                write!(f, "the Runner `{runner}` is disconnected: {reason}")
            }
            PortRefused::TooOld { runner, revision } => write!(
                f,
                "the Runner `{runner}` speaks revision {revision} of the runner protocol, \
                 without port streams (revision {} or later): update its pdo",
                crate::domain::contract::PORT_STREAM_REVISION
            ),
            PortRefused::Refused { runner, reason } => {
                write!(f, "the Runner `{runner}` cannot connect: {reason}")
            }
        }
    }
}

impl RunnerRegistry {
    /// One connection to `port` on the loopback of the Runner `run_id` is
    /// on now; `None` when that is the embedded Runner, the daemon's own
    /// machine.
    pub async fn open_port(
        &self,
        run_id: &str,
        port: u16,
    ) -> Option<Result<PortConnection, PortRefused>> {
        let runner = self.provided_for(run_id)?;
        Some(runner.open_port(port).await)
    }
}
