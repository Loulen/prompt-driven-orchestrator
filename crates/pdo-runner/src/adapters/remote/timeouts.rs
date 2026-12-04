//! How long the daemon waits on a provided Runner.

use std::time::Duration;

/// How long the daemon waits on a Runner.
#[derive(Debug, Clone, Copy)]
pub struct RemoteTimeouts {
    /// A command (a launch, a session gesture).
    pub command: Duration,
    /// A long one: the clone of a Run, a delivery and its push.
    pub long: Duration,
    /// A probe the decision side waits on (a pane capture, an inventory).
    pub probe: Duration,
    /// Past it without a heartbeat, the Runner's sessions are unknown
    /// (never dead).
    pub heartbeat: Duration,
}

impl Default for RemoteTimeouts {
    fn default() -> Self {
        Self {
            command: Duration::from_secs(60),
            long: Duration::from_secs(600),
            probe: Duration::from_secs(5),
            heartbeat: Duration::from_secs(30),
        }
    }
}
