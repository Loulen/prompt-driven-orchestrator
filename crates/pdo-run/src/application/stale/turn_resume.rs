//! The lift of a `turn_ended` wait when the agent takes up a turn again on its
//! own (CORE-495, ADR-0113 §3): woken by the end of its background work, with
//! no person in the loop. The liveness sweep constates it, for every harness
//! with a turn-end substrate.

use std::time::SystemTime;

use tracing::{info, warn};

use super::assess::{informational_event, NodeProbes};
use crate::application::events::{append_event, load_events};
use crate::domain::declared_wait::SOURCE_AGENT_RESUMED;
use crate::domain::event::{Event, EventKind};
use crate::domain::projection;
use crate::domain::state::{AwaitingInfo, RunState, AWAITING_CAUSE_TURN_ENDED};
use crate::Runs;

/// Whether the agent of a node waiting on `wait` took up a turn again on its
/// own: the `NodeResumed` of source [`SOURCE_AGENT_RESUMED`] that lifts it, or
/// `None`.
///
/// Only a `turn_ended` wait: a wait the agent declared (`pdo wait-user`, its
/// native question), a refused completion or a harness's dialog keeps its
/// question until a person answers. Only on a harness with a turn-end
/// substrate, and only on a tail written **after** the wait was declared that
/// its harness reads as a turn at work again, or as background work still
/// open (CORE-532: the turn end was read in a transcript copy a beat late,
/// a Runner's mirror, before the launch of that work reached it): a tail older
/// than the wait is the turn that ended, and an unreadable one says nothing.
pub fn assess_turn_resume(
    probes: &impl NodeProbes,
    run_id: &str,
    node_id: &str,
    iter: i64,
    wait: &AwaitingInfo,
    harness: &str,
) -> Option<Event> {
    if wait.cause != AWAITING_CAUSE_TURN_ENDED
        || !pdo_harness::probes::capabilities(harness).turn_end
    {
        return None;
    }
    let declared_at: SystemTime = chrono::DateTime::parse_from_rfc3339(&wait.since)
        .ok()?
        .with_timezone(&chrono::Utc)
        .into();
    let tail = probes.transcript_tail()?;
    let resumed = tail.mtime > declared_at
        && (pdo_harness::probes::turn_resumed(harness, &tail.text)
            || pdo_harness::probes::background_work_open(harness, &tail.text));
    resumed.then(|| {
        informational_event(
            EventKind::NodeResumed,
            run_id,
            node_id,
            iter,
            serde_json::json!({ "source": SOURCE_AGENT_RESUMED }),
        )
    })
}

/// Lift the `turn_ended` wait of `(node_id, iter)` of `run` when its agent took
/// up a turn again ([`assess_turn_resume`]). The sweep's snapshot may be a tick
/// old: the Run's log is read again, and only the very wait the snapshot showed
/// is lifted, never one declared since (a `pdo wait-user` keeps its question).
pub(crate) async fn lift_resumed_turn(
    state: &Runs,
    probes: &impl NodeProbes,
    run: &RunState,
    node_id: &str,
    iter: i64,
    harness: &str,
) {
    let run_id = &run.run_id;
    let Some(wait) = run.nodes.get(node_id).and_then(|n| n.awaiting.as_ref()) else {
        return;
    };
    let Some(event) = assess_turn_resume(probes, run_id, node_id, iter, wait, harness) else {
        return;
    };
    let still_waiting = match load_events(state, run_id).await {
        Ok(events) => projection::project(&events)
            .and_then(|fresh| fresh.nodes.get(node_id)?.awaiting.clone())
            .is_some_and(|fresh| &fresh == wait),
        Err(_) => false,
    };
    if !still_waiting {
        return;
    }
    match append_event(state, &event).await {
        Ok(()) => info!(
            "Stale detector: node {node_id} in run {run_id} — its agent resumed on its own; \
             the wait of its turn end is lifted"
        ),
        Err(e) => warn!(
            "Stale detector: the resumed turn of {node_id} in run {run_id} was not recorded: {e}"
        ),
    }
}
