//! The in-memory transport: a Runner inside the daemon hands its events to a
//! channel the decision side reads. Commands are direct calls on the
//! [`crate::application::Runner`] port; nothing is serialized.

use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

use crate::application::transport::EventSink;
use crate::domain::contract::Sequenced;

/// The Runner's end of the channel.
#[derive(Debug, Clone)]
pub struct InMemorySink(UnboundedSender<Sequenced>);

impl EventSink for InMemorySink {
    fn send(&self, event: Sequenced) {
        // A closed channel (the daemon is going down) drops the event; a
        // reliable one stays in the Runner's outbox.
        let _ = self.0.send(event);
    }
}

/// A fresh transport: the sink a Runner sends to, the receiver the decision
/// side reads.
pub fn in_memory_transport() -> (InMemorySink, UnboundedReceiver<Sequenced>) {
    let (tx, rx) = unbounded_channel();
    (InMemorySink(tx), rx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::contract::RunnerEvent;

    #[tokio::test]
    async fn what_the_runner_sends_the_decision_side_reads_in_order() {
        let (sink, mut rx) = in_memory_transport();
        sink.send(Sequenced {
            seq: 1,
            event: RunnerEvent::Heartbeat,
        });
        sink.send(Sequenced {
            seq: 2,
            event: RunnerEvent::Heartbeat,
        });
        assert_eq!(rx.recv().await.unwrap().seq, 1);
        assert_eq!(rx.recv().await.unwrap().seq, 2);
    }
}
