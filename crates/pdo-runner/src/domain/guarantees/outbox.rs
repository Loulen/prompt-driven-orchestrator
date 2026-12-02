//! The Runner's outbox: every event gets its number; a reliable one stays
//! until the decision side acknowledges it, and is sent again until then.

use std::collections::BTreeMap;

use crate::domain::contract::{DeliveryClass, EventSeq, RunnerEvent, Sequenced};

/// The events a Runner emitted and the reliable ones not yet acknowledged.
#[derive(Debug, Default)]
pub struct Outbox {
    next: EventSeq,
    pending: BTreeMap<EventSeq, RunnerEvent>,
}

impl Outbox {
    /// Number `event` and keep it when reliable: what to send now.
    pub fn push(&mut self, event: RunnerEvent) -> Sequenced {
        self.next += 1;
        let seq = self.next;
        if event.class() == DeliveryClass::Reliable {
            self.pending.insert(seq, event.clone());
        }
        Sequenced { seq, event }
    }

    /// The decision side applied event `seq`: never send it again.
    pub fn ack(&mut self, seq: EventSeq) {
        self.pending.remove(&seq);
    }

    /// Every reliable event not yet acknowledged, oldest first: what to send
    /// again (on a timer, and when the link opens again).
    pub fn unacknowledged(&self) -> Vec<Sequenced> {
        self.pending
            .iter()
            .map(|(seq, event)| Sequenced {
                seq: *seq,
                event: event.clone(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::contract::AttemptKey;

    #[test]
    fn a_reliable_event_stays_until_acknowledged_a_best_effort_one_never_stays() {
        let mut outbox = Outbox::default();
        let ended = outbox.push(RunnerEvent::CompletionRequested {
            key: AttemptKey::new("r", "n", 1, 1),
            call: None,
            files: vec![],
        });
        let beat = outbox.push(RunnerEvent::Heartbeat);
        assert_eq!((ended.seq, beat.seq), (1, 2));
        assert_eq!(outbox.unacknowledged(), vec![ended.clone()]);
        assert_eq!(outbox.unacknowledged(), vec![ended.clone()], "sent again");
        outbox.ack(ended.seq);
        assert!(outbox.unacknowledged().is_empty());
    }
}
