//! A session death a Runner told (`SessionEnded`, CORE-399): the same verdict
//! as the liveness sweep's (ADR-0032, ADR-0049: the node `Interrupted`, its
//! session reaped, its slot freed), with the cause the Runner read (exit
//! status, last lines), and without waiting for the next sweep. A harness that
//! exited on the answer to its dialog fails its node instead (CORE-400).

use std::time::SystemTime;

use pdo_runner::AttemptKey;
use tracing::{info, warn};

use super::detector::session_holding_nodes;
use crate::application::events::{append_event, load_events};
use crate::application::node::reap::reap_node_session;
use crate::application::paths::effective_repo_root;
use crate::application::scheduler::node_completion::retry_waiting_nodes;
use crate::application::scheduler::stall::reconcile_run_level_stall;
use crate::domain::attempt::current_attempt;
use crate::domain::event::{Event, EventKind};
use crate::domain::harness_dialog::{dialog_exit_events, exited_on_dialog};
use crate::domain::{projection, state};
use crate::Runs;

/// The machine slug of a session death, as the sweep's.
const SESSION_DIED: &str = "session_died";

/// Whether the death of Tentative `key` still has a node to interrupt in
/// `events`: its iteration holds a session, and runs that very attempt.
pub(crate) fn death_applies(events: &[Event], run: &state::RunState, key: &AttemptKey) -> bool {
    session_holding_nodes(run)
        .iter()
        .any(|(node, iter, _)| node == &key.node_id && *iter == key.iter)
        && current_attempt(events, &key.node_id, key.iter) == key.attempt
}

/// The event that interrupts `key`'s node for a session death told by its
/// Runner as `reason`.
pub(crate) fn death_event(key: &AttemptKey, reason: &str) -> Event {
    Event {
        id: None,
        run_id: key.run_id.clone(),
        ts: pdo_kernel::clock::now_iso(),
        kind: EventKind::NodeInterrupted,
        node_id: Some(key.node_id.clone()),
        iter: Some(key.iter),
        payload: Some(serde_json::json!({
            "reason": format!("{SESSION_DIED}: {reason}"),
            "reason_code": SESSION_DIED,
            "source": "runner",
        })),
    }
}

/// What became of a session death told by a Runner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeathApplied {
    /// The node is interrupted.
    Applied,
    /// Nothing to do: the node settled, or a newer attempt runs.
    Moot,
    /// The log could not be read or written: to be told again.
    Failed,
}

/// Apply the death of Tentative `key`'s session: the node interrupted with
/// `reason`, its session reaped, the waiting nodes retried. A death that no
/// longer applies (the node settled, a newer attempt runs) changes nothing.
pub async fn end_dead_session(runs: &Runs, key: &AttemptKey, reason: &str) -> DeathApplied {
    let events = match load_events(runs, &key.run_id).await {
        Ok(events) => events,
        Err(e) => {
            warn!("{key}: the session death could not read its Run's log: {e}");
            return DeathApplied::Failed;
        }
    };
    let Some(run) = projection::project(&events) else {
        return DeathApplied::Moot;
    };
    if !death_applies(&events, &run, key) {
        info!("{key}: a session death told by its Runner after its node moved on — ignored");
        return DeathApplied::Moot;
    }
    // `append_event` re-validates against the state as it is now: a node that
    // settled meanwhile never receives it (a refusal, not a failure).
    // CORE-400: the answer to its harness's dialog exited it: the node fails
    // and the Run parks, saying so.
    let (event, parked) = match exited_on_dialog(&events, &key.node_id, key.iter, SystemTime::now())
    {
        Some(summary) => {
            let [failed, parked] =
                dialog_exit_events(&key.run_id, &key.node_id, key.iter, &summary);
            (failed, Some(parked))
        }
        None => (death_event(key, reason), None),
    };
    if let Err(e) = append_event(runs, &event).await {
        warn!("{key}: the session death was not recorded: {e}");
        return if still_applies(runs, key).await {
            DeathApplied::Failed
        } else {
            DeathApplied::Moot
        };
    }
    if let Some(parked) = parked {
        if let Err(e) = append_event(runs, &parked).await {
            warn!("{key}: the Run was not parked on the harness's exit: {e}");
        }
    }
    info!("{key}: session died on its Runner — {reason}");
    let repo_root = effective_repo_root(runs, &run);
    reap_node_session(
        runs,
        &repo_root,
        &key.run_id,
        &key.node_id,
        key.iter,
        !run.sandbox.is_off(),
    );
    retry_waiting_nodes(runs).await;
    reconcile_run_level_stall(runs, &key.run_id).await;
    DeathApplied::Applied
}

/// Whether the death of `key` still has a node to interrupt, read again; a
/// log that cannot be read says yes (told again later).
async fn still_applies(runs: &Runs, key: &AttemptKey) -> bool {
    match load_events(runs, &key.run_id).await {
        Ok(events) => {
            projection::project(&events).is_some_and(|run| death_applies(&events, &run, key))
        }
        Err(_) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::projection::project;

    fn event(kind: EventKind, node: Option<&str>, payload: Option<serde_json::Value>) -> Event {
        Event {
            id: None,
            run_id: "r".into(),
            ts: "2026-12-01T00:00:00Z".into(),
            kind,
            node_id: node.map(String::from),
            iter: node.map(|_| 1),
            payload,
        }
    }

    fn started(attempt: u32) -> Event {
        event(
            EventKind::NodeStarted,
            Some("n"),
            Some(serde_json::json!({ "attempt": attempt })),
        )
    }

    fn run_started() -> Event {
        event(
            EventKind::RunStarted,
            None,
            Some(serde_json::json!({ "pipeline_name": "p" })),
        )
    }

    #[test]
    fn the_death_of_the_running_attempt_applies_an_older_one_or_a_settled_node_not() {
        let key = |attempt| AttemptKey::new("r", "n", 1, attempt);
        let log = vec![run_started(), started(1)];
        let run = project(&log).unwrap();
        assert!(death_applies(&log, &run, &key(1)));
        // A restart opened attempt 2: the death of attempt 1 is its kill.
        let restarted = vec![run_started(), started(1), started(2)];
        let run = project(&restarted).unwrap();
        assert!(!death_applies(&restarted, &run, &key(1)));
        assert!(death_applies(&restarted, &run, &key(2)));
        // The node completed: its session's end is no death.
        let mut completed = log.clone();
        completed.push(event(EventKind::NodeCompleted, Some("n"), None));
        let run = project(&completed).unwrap();
        assert!(!death_applies(&completed, &run, &key(1)));
    }

    #[test]
    fn the_death_interrupts_the_node_with_the_runners_cause_under_the_sweeps_code() {
        let e = death_event(
            &AttemptKey::new("r", "n", 1, 2),
            "the session s ended with exit code 3 on Runner r1",
        );
        assert_eq!(e.kind, EventKind::NodeInterrupted);
        assert_eq!(e.node_id.as_deref(), Some("n"));
        assert_eq!(e.iter, Some(1));
        let payload = e.payload.unwrap();
        assert_eq!(
            payload["reason"],
            "session_died: the session s ended with exit code 3 on Runner r1"
        );
        assert_eq!(payload["reason_code"], "session_died");
    }
}
