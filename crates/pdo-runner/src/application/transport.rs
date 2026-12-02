//! How a Runner's events reach the decision side.

use crate::domain::contract::Sequenced;

/// Where a Runner sends its numbered events. The in-memory transport hands
/// them to a channel the daemon reads; another transport would put them on a
/// wire. Sending never blocks and never fails loudly: a reliable event that
/// does not arrive is sent again from the Runner's outbox until acknowledged.
pub trait EventSink: Send + Sync {
    fn send(&self, event: Sequenced);
}

/// A sink that drops everything: a Runner nobody listens to yet.
#[derive(Debug, Default, Clone, Copy)]
pub struct Discard;

impl EventSink for Discard {
    fn send(&self, _event: Sequenced) {}
}
