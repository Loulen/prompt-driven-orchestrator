//! A start given back on the log: the daemon stopped between a node's
//! `NodeStarted` and the opening of its session, and the next daemon says so
//! with a `NodeInvalidated`.

use super::{Event, EventKind};

/// In the payload of a `NodeInvalidated`: `false` when the daemon stopped
/// between the node's `NodeStarted` and the opening of its session
/// ([`Event::gives_back_a_start`]).
pub const SESSION_OPENED: &str = "session_opened";

impl Event {
    /// Whether this `NodeInvalidated` gives back a start whose session never
    /// opened ([`SESSION_OPENED`]): the Run reads as if the node had not
    /// started.
    pub fn gives_back_a_start(&self) -> bool {
        self.kind == EventKind::NodeInvalidated
            && self
                .payload
                .as_ref()
                .and_then(|p| p.get(SESSION_OPENED)?.as_bool())
                == Some(false)
    }
}
