//! What the Runner sends without being asked (CORE-387): the reliable events
//! it sends again until the decision side acknowledges them, and its
//! best-effort gauges. Each one is ruled on the link — applied once per
//! Tentative, against the event log when the link's ledger does not know it
//! (after a restart of the daemon) — then acknowledged.
//!
//! A Runner an extension provides sends one more (CORE-388): the
//! `CompletionRequested` its relay made of an agent's `pdo complete`, with the
//! call and the outputs. It is applied here: ruled on the link without being
//! recorded, the call answered by the daemon's API through the registry, and
//! recorded only once granted — a refused completion leaves the Tentative
//! free to complete again. A copy resent while the first is being applied is
//! left for later.
//!
//! A provided Runner also tells the death of a Tentative's session
//! (`SessionEnded`, CORE-399), with its exit status and last lines: the node
//! is interrupted as the liveness sweep would, at once.
//!
//! The embedded Runner answers every command with its reply, which the caller
//! applies and acknowledges at once; what reaches this loop is a reply the
//! decision side never acknowledged. Its effect is already in the log (the
//! reservation precedes the launch, ADR-0038; the completion's events precede
//! its acknowledgement), so it is acknowledged and logged, never applied twice.

use std::sync::Arc;

use pdo_runner::domain::contract::{HostDiagnostics, RunnerEvent, Sequenced};
use pdo_runner::domain::guarantees::Admission;
use pdo_runner::AttemptKey;
use tokio::sync::mpsc::UnboundedReceiver;
use tracing::debug;

use crate::application::events::load_events;
use crate::application::stale::runner_death::{end_dead_session, DeathApplied};
use crate::domain::event::{Event, EventKind};
use crate::Runs;

/// Rule on, then acknowledge, every event the Runner sends until its transport
/// closes.
pub async fn consume_runner_events(runs: Arc<Runs>, mut events: UnboundedReceiver<Sequenced>) {
    while let Some(event) = events.recv().await {
        // A completion is applied through the daemon's own API, which may
        // take its time (a delivery): on its own task, so the events behind
        // it are not held.
        if matches!(event.event, RunnerEvent::CompletionRequested { .. }) {
            let runs = runs.clone();
            tokio::spawn(async move { rule_on(&runs, &event).await });
        } else {
            rule_on(&runs, &event).await;
        }
    }
}

/// One event: ruled on the link, acknowledged.
pub async fn rule_on(runs: &Runs, event: &Sequenced) {
    if let RunnerEvent::CompletionRequested { key, .. } = &event.event {
        return rule_on_completion(runs, event, key).await;
    }
    if let RunnerEvent::SessionEnded { key, reason, host } = &event.event {
        return rule_on_session_end(runs, event, key, reason, host.as_ref()).await;
    }
    let log = match event.event.key() {
        Some(key) => load_events(runs, &key.run_id).await.unwrap_or_default(),
        None => Vec::new(),
    };
    // A Fin de nœud is the reply of a delivery, which records it once the
    // node is settled: a copy resent meanwhile (a provided Runner resends on a
    // timer) is ruled without being recorded, and left unacknowledged while
    // nothing settled it, so the delivery still applies its reply.
    if let RunnerEvent::NodeEnded(ended) = &event.event {
        match runs
            .runner_link()
            .rule(event, || already_applied(&log, &event.event))
        {
            Admission::Fresh => debug!(
                "runner: a copy of the Fin de nœud of {} before its node settled — left for later",
                ended.key
            ),
            Admission::Duplicate | Admission::Stale => runs.runner_link().ack(event),
        }
        return;
    }
    let admission = runs
        .runner_link()
        .admit(event, || already_applied(&log, &event.event));
    debug!("runner: {} ruled {admission:?}", event.event.kind());
    runs.runner_link().ack(event);
}

/// The death of a Tentative's session a provided Runner told: the node
/// interrupted with its cause, once per Tentative. A death told while the
/// Tentative's completion is applied is left for later: once the completion
/// settled the node, its copy changes nothing.
async fn rule_on_session_end(
    runs: &Runs,
    event: &Sequenced,
    key: &AttemptKey,
    reason: &str,
    host: Option<&HostDiagnostics>,
) {
    let completing = runs
        .completions_in_flight
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains(key);
    if completing {
        debug!(
            "runner: the session of {key} ended while its completion is applied — left for later"
        );
        return;
    }
    let link = runs.runner_link();
    match link.rule(event, || false) {
        Admission::Fresh => match end_dead_session(runs, key, reason, host).await {
            DeathApplied::Applied | DeathApplied::Moot => link.settled(event),
            // Neither recorded nor acknowledged: the Runner tells it again.
            DeathApplied::Failed => {
                debug!("runner: the session death of {key} could not be applied — left for later")
            }
        },
        Admission::Duplicate | Admission::Stale => link.ack(event),
    }
}

/// A completion a provided Runner relayed: applied once per Tentative.
async fn rule_on_completion(runs: &Runs, event: &Sequenced, key: &AttemptKey) {
    let fresh = runs
        .completions_in_flight
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(key.clone());
    if !fresh {
        debug!("runner: a copy of the completion of {key} while it is applied — left for later");
        return;
    }
    let log = load_events(runs, &key.run_id).await.unwrap_or_default();
    let link = runs.runner_link();
    // A completion of a Tentative a later one replaced (its session left on a
    // Runner presumed lost) is never applied: the node waits for its own.
    match link.rule(event, || {
        crate::domain::attempt::settled_in_log(&log, &key.node_id, key.iter)
            || crate::domain::attempt::superseded_in_log(&log, key)
    }) {
        Admission::Fresh => match runs.runners().apply_completion(event).await {
            Some(status) if (200..300).contains(&status) => link.settled(event),
            Some(status) => {
                debug!("runner: the completion of {key} was refused ({status}): not recorded");
                link.ack(event);
            }
            None => link.ack(event),
        },
        Admission::Duplicate | Admission::Stale => {
            runs.runners().answer_duplicate(event);
            link.ack(event);
        }
    }
    runs.completions_in_flight
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(key);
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
