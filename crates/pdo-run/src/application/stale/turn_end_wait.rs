//! The `turn_ended` wait of a harness whose turn end no hook reports
//! (`copilot`, CORE-498, ADR-0113): the liveness sweep reads the turn end in
//! the journal, after its quiet window, and declares the wait of an
//! interactive node, unless background work is open. [`follow_turn`] is the
//! sweep's one entry for the agent's turn, the lift of CORE-495 included.

use std::time::SystemTime;

use super::assess::NodeProbes;
use super::detector::quiet_long_enough;
use crate::domain::event::{Event, EventKind};
use crate::domain::state::RunState;
use crate::Runs;

/// Whether the sweep declares the `turn_ended` wait of `(node_id, iter)`, a
/// running node not awaiting anyone: its harness reports no turn end by a hook,
/// the iteration is interactive, and its journal tail shows a finished turn,
/// quiet for the turn-end window, with no background work open, and written
/// **after** the last lift of a wait of this attempt. A turn end older than that lift is the turn a person already
/// answered: declaring it again would park the node before its agent reads
/// the answer.
pub fn assess_swept_turn_end(
    probes: &impl NodeProbes,
    events: &[Event],
    node_id: &str,
    iter: i64,
    interactive: bool,
    harness: &str,
    now: SystemTime,
) -> bool {
    if !interactive || !pdo_harness::probes::sweep_declares_turn_end_wait(harness) {
        return false;
    }
    let Some(tail) = probes.transcript_tail() else {
        return false;
    };
    quiet_long_enough(tail.mtime, now)
        && last_hand_back(events, node_id, iter).is_none_or(|at| tail.mtime > at)
        && pdo_harness::probes::turn_ended(harness, &tail.text)
        && !pdo_harness::probes::background_work_open(harness, &tail.text)
}

/// When a wait of the current attempt of `(node_id, iter)` was last lifted:
/// its latest `NodeResumed` since its latest `NodeStarted`. A start pins a
/// fresh agent session, hence a fresh journal: it bounds nothing itself.
fn last_hand_back(events: &[Event], node_id: &str, iter: i64) -> Option<SystemTime> {
    let mut last = None;
    for e in events {
        if e.node_id.as_deref() != Some(node_id) || e.iter.unwrap_or(1) != iter {
            continue;
        }
        match e.kind {
            EventKind::NodeStarted => last = None,
            EventKind::NodeResumed => {
                last = chrono::DateTime::parse_from_rfc3339(&e.ts)
                    .ok()
                    .map(|at| SystemTime::from(at.with_timezone(&chrono::Utc)));
            }
            _ => {}
        }
    }
    last
}

/// The agent's turn on `(node_id, iter, awaiting)` of `run`, a node its
/// assessment left running: a node waiting has its `turn_ended` wait lifted
/// when its agent resumed (CORE-495); a node at work has it declared when
/// [`assess_swept_turn_end`] says so (CORE-498), through the session context's
/// own turn-end rule (which reads the background work again and never
/// replaces another wait). The latest lap only: a node carries one wait, which
/// the questions of the other items of a collection would overwrite.
pub(crate) async fn follow_turn(
    state: &Runs,
    probes: &impl NodeProbes,
    events: &[Event],
    run: &RunState,
    (node_id, iter, awaiting): (&str, i64, bool),
    harness: &str,
    now: SystemTime,
) {
    if run.nodes.get(node_id).is_none_or(|n| n.iter != iter) {
        return;
    }
    if awaiting {
        super::turn_resume::lift_resumed_turn(state, probes, run, node_id, iter, harness).await;
        return;
    }
    let interactive = run
        .nodes
        .get(node_id)
        .and_then(|n| n.iterations.iter().find(|i| i.iter == iter))
        .is_some_and(|i| i.interactive);
    if assess_swept_turn_end(probes, events, node_id, iter, interactive, harness, now) {
        state
            .waits
            .on_swept_turn_end(&run.run_id, node_id, iter)
            .await;
    }
}
