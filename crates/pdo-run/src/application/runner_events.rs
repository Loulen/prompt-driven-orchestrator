//! What the Runner sends without being asked (CORE-387): the reliable events
//! it sends again until the decision side acknowledges them, and its
//! best-effort gauges. Each one is ruled on the link — applied once per
//! Tentative, against the event log when the link's ledger does not know it
//! (after a restart of the daemon) — then acknowledged.
//!
//! The embedded Runner answers every command with its reply, which the caller
//! applies and acknowledges at once; what reaches this loop is a reply the
//! decision side never acknowledged. Its effect is already in the log (the
//! reservation precedes the launch, ADR-0038; the completion's events precede
//! its acknowledgement), so it is acknowledged and logged, never applied twice.

use std::sync::Arc;

use pdo_runner::domain::contract::{RunnerEvent, Sequenced};
use pdo_runner::domain::guarantees::Admission;
use tokio::sync::mpsc::UnboundedReceiver;
use tracing::{debug, warn};

use crate::application::events::load_events;
use crate::domain::event::{Event, EventKind};
use crate::Runs;

/// Rule on, then acknowledge, every event the Runner sends until its transport
/// closes.
pub async fn consume_runner_events(runs: Arc<Runs>, mut events: UnboundedReceiver<Sequenced>) {
    while let Some(event) = events.recv().await {
        rule_on(&runs, &event).await;
    }
}

/// One event: ruled on the link, acknowledged.
pub async fn rule_on(runs: &Runs, event: &Sequenced) {
    let log = match event.event.key() {
        Some(key) => load_events(runs, &key.run_id).await.unwrap_or_default(),
        None => Vec::new(),
    };
    let admission = runs
        .runner_link()
        .admit(event, || already_applied(&log, &event.event));
    match (admission, &event.event) {
        (Admission::Fresh, RunnerEvent::NodeEnded(ended)) => warn!(
            "runner: a Fin de nœud for {} arrived that no completion applied — acknowledged; \
             the liveness sweep and the boot recovery rule on its node",
            ended.key
        ),
        (admission, event) => debug!("runner: {} ruled {admission:?}", event.kind()),
    }
    runs.runner_link().ack(event);
}

/// Whether the log already holds the effect of `event`.
fn already_applied(log: &[Event], event: &RunnerEvent) -> bool {
    let Some(key) = event.key() else {
        return false;
    };
    match event {
        RunnerEvent::NodeEnded(_) => {
            crate::domain::attempt::settled_in_log(log, &key.node_id, key.iter)
        }
        // The reservation precedes the launch (ADR-0038): a launched Tentative
        // has its `NodeStarted`.
        RunnerEvent::NodeLaunched { .. } => log.iter().any(|e| {
            e.kind == EventKind::NodeStarted
                && e.node_id.as_deref() == Some(key.node_id.as_str())
                && e.iter.unwrap_or(1) == key.iter
        }),
        _ => false,
    }
}
