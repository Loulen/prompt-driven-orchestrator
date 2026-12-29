//! The answer to a launch that came once its Tentative had moved on
//! (CORE-506): on a provided Runner, a launch takes its time, and meanwhile
//! the node may be stopped or restarted. Whatever the launch created then is
//! stopped as its answer arrives: no session outlives its Tentative with a
//! revoked token.

use pdo_runner::AttemptKey;
use tracing::{info, warn};

use crate::application::events::load_events;
use crate::domain::attempt::superseded_in_log;
use crate::domain::event::Event;
use crate::domain::state::{NodeStatus, RunStatus};
use crate::domain::{projection, state};
use crate::Runs;

/// Whether the session Tentative `key` launched no longer has a node to run
/// for: a later Tentative runs its iteration, or its iteration was stopped,
/// interrupted or failed meanwhile, even if the operator skipped it since
/// (`Skipped`: on an iteration that was launched, only that skip gives it), or
/// is out of the state: its `NodeStarted`, written before its launch, put it
/// there, so a Retry or a reopen took it out since (CORE-690). A
/// Tentative its node completed is not one (the reap of its completion freezes
/// its pane, then stops it), nor one whose node runs or waits for its user. Its
/// own lap says it: the node may read `interrupted` for another item of its
/// collection.
pub(crate) fn moved_on(events: &[Event], run: &state::RunState, key: &AttemptKey) -> bool {
    if superseded_in_log(events, key) {
        return true;
    }
    run.nodes
        .get(&key.node_id)
        .and_then(|node| node.lap_status(key.iter))
        .is_none_or(|status| {
            matches!(
                status,
                NodeStatus::Failed
                    | NodeStatus::Stopped
                    | NodeStatus::Stale
                    | NodeStatus::Interrupted
                    | NodeStatus::Skipped
            )
        })
}

/// The launch of Tentative `key` answered (`session` created): stop the
/// session when its Tentative moved on meanwhile ([`moved_on`]), only if it
/// still runs that Tentative. Whether it was stopped.
pub async fn stop_if_moved_on(runs: &Runs, key: &AttemptKey, session: &str) -> bool {
    let events = match load_events(runs, &key.run_id).await {
        Ok(events) => events,
        Err(e) => {
            warn!("{key}: its launch answered, its Run's log unread: {e}");
            return false;
        }
    };
    let Some(run) = projection::project(&events) else {
        return false;
    };
    if !moved_on(&events, &run, key) {
        return false;
    }
    let stopped = runs
        .runner()
        .stop_tentative(key, session, !run.sandbox.is_off());
    info!(
        "{key}: its launch answered once its node had moved on — session {session} {}",
        if stopped { "stopped" } else { "already gone" }
    );
    // A launch that outlived its Run's teardown made its Dossier privé again.
    if run.status == RunStatus::Archived {
        if let Err(e) = runs.runner().remove_private_dir(&key.run_id) {
            warn!("{key}: {e:#}");
        }
    }
    stopped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::event::EventKind;
    use crate::domain::projection::project;

    fn event(kind: EventKind, payload: Option<serde_json::Value>) -> Event {
        let of_node = kind != EventKind::RunStarted;
        Event {
            id: None,
            run_id: "r".into(),
            ts: "2026-12-10T00:00:00Z".into(),
            kind,
            node_id: of_node.then(|| "n".into()),
            iter: of_node.then_some(1),
            payload,
        }
    }

    fn log(after_start: &[Event]) -> Vec<Event> {
        let mut log = vec![
            event(
                EventKind::RunStarted,
                Some(serde_json::json!({ "pipeline_name": "p" })),
            ),
            event(
                EventKind::NodeStarted,
                Some(serde_json::json!({ "attempt": 1 })),
            ),
        ];
        log.extend_from_slice(after_start);
        log
    }

    fn moved(log: &[Event], attempt: u32) -> bool {
        moved_on(
            log,
            &project(log).unwrap(),
            &AttemptKey::new("r", "n", 1, attempt),
        )
    }

    #[test]
    fn a_launch_whose_node_still_runs_it_has_not_moved_on() {
        assert!(!moved(&log(&[]), 1));
    }

    #[test]
    fn a_launch_replaced_by_a_later_tentative_has_moved_on() {
        let restarted = log(&[event(
            EventKind::NodeStarted,
            Some(serde_json::json!({ "attempt": 2 })),
        )]);
        assert!(moved(&restarted, 1));
        assert!(!moved(&restarted, 2));
    }

    #[test]
    fn a_launch_whose_node_was_interrupted_has_moved_on() {
        let stopped = log(&[event(
            EventKind::NodeInterrupted,
            Some(serde_json::json!({ "reason": "stopped" })),
        )]);
        assert!(moved(&stopped, 1));
    }

    #[test]
    fn a_launch_whose_node_was_stopped_then_skipped_has_moved_on() {
        let skipped = log(&[
            event(EventKind::NodeStopped, None),
            event(
                EventKind::NodeCompleted,
                Some(serde_json::json!({ "source": "skip_node", "skipped": true })),
            ),
        ]);
        assert!(moved(&skipped, 1));
    }

    #[test]
    fn a_launch_whose_node_waits_for_its_user_has_not_moved_on() {
        let waiting = log(&[event(
            EventKind::NodeAwaitingUser,
            Some(serde_json::json!({ "cause": "dialog" })),
        )]);
        assert!(!moved(&waiting, 1));
    }

    #[test]
    fn a_launch_whose_node_completed_is_left_to_the_reap_of_its_completion() {
        let completed = log(&[event(EventKind::NodeCompleted, None)]);
        assert!(!moved(&completed, 1));
    }

    /// The node of a collection reads `interrupted` for its dead item: the
    /// session another one just got is not stopped for it.
    #[test]
    fn a_launch_beside_a_dead_item_has_not_moved_on() {
        let of_lap = |kind, iter| Event {
            iter: Some(iter),
            ..event(kind, Some(serde_json::json!({ "attempt": 1 })))
        };
        let region = serde_json::json!({ "region_id": "c", "total_items": 2, "entry": "n" });
        let mut log = log(&[
            of_lap(EventKind::NodeStarted, 2),
            of_lap(EventKind::NodeInterrupted, 1),
        ]);
        let mut opened = event(EventKind::CollectionStarted, Some(region));
        (opened.node_id, opened.iter) = (None, None);
        log.insert(1, opened);
        let run = project(&log).unwrap();
        assert_eq!(run.nodes["n"].status, NodeStatus::Interrupted);
        assert!(!moved_on(&log, &run, &AttemptKey::new("r", "n", 2, 1)));
        assert!(moved_on(&log, &run, &AttemptKey::new("r", "n", 1, 1)));
    }

    /// What a Retry writes before its own start: the node stopped, then out
    /// of the state.
    fn retried() -> Vec<Event> {
        log(&[
            event(EventKind::NodeStopped, None),
            event(EventKind::NodeInvalidated, None),
        ])
    }

    /// CORE-690: a Retry opens the next iteration.
    #[test]
    fn a_launch_whose_node_was_retried_since_has_moved_on() {
        let mut log = retried();
        log.push(Event {
            iter: Some(2),
            ..event(
                EventKind::NodeStarted,
                Some(serde_json::json!({ "attempt": 1 })),
            )
        });
        let run = project(&log).unwrap();
        assert!(moved_on(&log, &run, &AttemptKey::new("r", "n", 1, 1)));
        assert!(!moved_on(&log, &run, &AttemptKey::new("r", "n", 2, 1)));
    }

    /// A node after the retried one: invalidated, not started again yet.
    #[test]
    fn a_launch_whose_node_was_invalidated_has_moved_on() {
        assert!(moved(&retried(), 1));
    }

    /// A Retry in a bounded loop starts the same iteration again.
    #[test]
    fn a_launch_whose_loop_lap_was_retried_since_has_moved_on() {
        let mut log = retried();
        log.push(event(
            EventKind::NodeStarted,
            Some(serde_json::json!({ "attempt": 2 })),
        ));
        assert!(moved(&log, 1));
        assert!(!moved(&log, 2));
    }

    /// The reopen takes an interrupted node out of the state, with no event
    /// of its own.
    #[test]
    fn a_launch_whose_run_was_reopened_since_has_moved_on() {
        let mut reopen = event(
            EventKind::CommandIssued,
            Some(serde_json::json!({ "command": "reopen_run" })),
        );
        (reopen.node_id, reopen.iter) = (None, None);
        let reopened = log(&[
            event(
                EventKind::NodeInterrupted,
                Some(serde_json::json!({ "reason": "session_died" })),
            ),
            event(
                EventKind::RunInterrupted,
                Some(serde_json::json!({ "reason": "node_interrupted" })),
            ),
            reopen,
        ]);
        assert!(!project(&reopened).unwrap().nodes.contains_key("n"));
        assert!(moved(&reopened, 1));
    }
}
