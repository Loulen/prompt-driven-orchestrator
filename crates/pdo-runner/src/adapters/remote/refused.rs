//! How a Runner says that a launch, or a resume, launched nothing: the prefix of
//! its answer, read back as the [`LaunchError`] of the port.

use super::RemoteRunner;
use crate::application::LaunchError;

/// What a launch on the Runner refused as a duplicate starts with.
const ALREADY_LAUNCHED: &str = "already_launched: ";

/// What a launch on the Runner refused for want of its harness starts with.
const HARNESS_MISSING: &str = "harness_missing: ";

/// What the Runner answers for `error`.
pub(crate) fn told(error: LaunchError) -> String {
    match error {
        LaunchError::AlreadyLaunched { reason } => format!("{ALREADY_LAUNCHED}{reason}"),
        LaunchError::HarnessMissing { reason } => format!("{HARNESS_MISSING}{reason}"),
        // Nothing runs: the failure is the reply.
        LaunchError::Failed(e) => format!("{e:#}"),
    }
}

impl RemoteRunner {
    /// Why the Runner launched nothing, from its answer `error`.
    pub(super) fn refused(&self, error: anyhow::Error) -> LaunchError {
        let message = format!("{error:#}");
        if let Some(reason) = message.strip_prefix(ALREADY_LAUNCHED) {
            return LaunchError::AlreadyLaunched {
                reason: reason.to_string(),
            };
        }
        match message.strip_prefix(HARNESS_MISSING) {
            Some(reason) => LaunchError::HarnessMissing {
                reason: self.as_shown(reason),
            },
            None => LaunchError::Failed(error),
        }
    }
}
