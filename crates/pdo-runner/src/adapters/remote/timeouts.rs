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
    /// The opening of a port stream (revision 7): the Runner's own
    /// connection to the app takes at most 2 s.
    pub port_open: Duration,
    /// The same, while the Runner left the last opening unanswered and sent
    /// no frame since: a link that drops its frames both ways gets its 502
    /// within a second, and a Runner back answers well within it. A link
    /// that loses only the daemon's frames still carries the Runner's
    /// heartbeats: each one brings the full wait back.
    pub port_open_silent: Duration,
}

impl Default for RemoteTimeouts {
    fn default() -> Self {
        Self {
            command: Duration::from_secs(60),
            long: Duration::from_secs(600),
            probe: Duration::from_secs(5),
            heartbeat: Duration::from_secs(30),
            port_open: Duration::from_secs(5),
            port_open_silent: Duration::from_secs(1),
        }
    }
}
