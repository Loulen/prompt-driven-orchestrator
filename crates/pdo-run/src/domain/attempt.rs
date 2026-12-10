//! The Tentative of an iteration (CORE-387): each `NodeStarted` of one
//! `(node, iter)` opens the next attempt, recorded in its payload; a reattach
//! re-appends the payload it resumes, so it keeps the attempt, but a resume
//! after the loss of its Runner records the next one (ADR-0050 §2). A log written
//! before attempts were recorded reads attempt 1.

use pdo_runner::AttemptKey;

use crate::domain::event::{Event, EventKind};

fn starts_of<'a>(
    events: &'a [Event],
    node_id: &'a str,
    iter: i64,
) -> impl Iterator<Item = &'a Event> + 'a {
    events.iter().filter(move |e| {
        e.kind == EventKind::NodeStarted
            && e.node_id.as_deref() == Some(node_id)
            && e.iter.unwrap_or(1) == iter
    })
}

/// The attempt a `NodeStarted` recorded, 1 when it recorded none.
fn recorded(event: &Event) -> u32 {
    event
        .payload
        .as_ref()
        .and_then(|p| p.get("attempt"))
        .and_then(|v| v.as_u64())
        .and_then(|v| u32::try_from(v).ok())
        .filter(|v| *v >= 1)
        .unwrap_or(1)
}

/// The attempt the next launch of `(node, iter)` opens: one past the highest
/// attempt the log holds for it, 1 for a first launch.
pub fn next_attempt(events: &[Event], node_id: &str, iter: i64) -> u32 {
    starts_of(events, node_id, iter)
        .map(recorded)
        .max()
        .map_or(1, |n| n + 1)
}

/// The attempt `(node, iter)` currently runs: the one its last `NodeStarted`
/// recorded, 1 when it never started.
pub fn current_attempt(events: &[Event], node_id: &str, iter: i64) -> u32 {
    starts_of(events, node_id, iter).last().map_or(1, recorded)
}

/// The key of the Tentative `(node, iter)` currently runs.
pub fn current_key(events: &[Event], run_id: &str, node_id: &str, iter: i64) -> AttemptKey {
    AttemptKey::new(
        run_id,
        node_id,
        iter,
        current_attempt(events, node_id, iter),
    )
}

/// Whether the log already settled `(node, iter)`'s current Tentative: a
/// completion after its last `NodeStarted`. What makes a Fin de nœud a
/// duplicate after a restart of the daemon, when the link's ledger is empty.
pub fn settled_in_log(events: &[Event], node_id: &str, iter: i64) -> bool {
    let of_iteration =
        |e: &&Event| e.node_id.as_deref() == Some(node_id) && e.iter.unwrap_or(1) == iter;
    events
        .iter()
        .filter(of_iteration)
        .fold(false, |settled, e| match e.kind {
            EventKind::NodeStarted => false,
            EventKind::NodeCompleted | EventKind::NodeAutoCompleted => true,
            _ => settled,
        })
}

/// Whether a later Tentative of `key`'s iteration started since `key`: what
/// `key` still reports (a completion from a session left on a Runner presumed
/// lost, after a Relaunch elsewhere) is never applied (ADR-0050 §2).
pub fn superseded_in_log(events: &[Event], key: &AttemptKey) -> bool {
    current_attempt(events, &key.node_id, key.iter) > key.attempt
}

#[cfg(test)]
mod tests {
    use super::*;

    fn started(node: &str, iter: i64, payload: Option<serde_json::Value>) -> Event {
        Event {
            id: None,
            run_id: "r".into(),
            ts: "2026-11-30T00:00:00Z".into(),
            kind: EventKind::NodeStarted,
            node_id: Some(node.into()),
            iter: Some(iter),
            payload,
        }
    }

    #[test]
    fn an_old_log_without_attempts_reads_one_then_a_restart_two_and_a_reattach_keeps_it() {
        // An old log: no `attempt` in the payload.
        let mut log = vec![started(
            "n",
            1,
            Some(serde_json::json!({"harness": "claude"})),
        )];
        assert_eq!(current_attempt(&log, "n", 1), 1);
        // A restart opens the next attempt.
        let next = next_attempt(&log, "n", 1);
        assert_eq!(next, 2);
        let restart = serde_json::json!({"harness": "claude", "attempt": next});
        log.push(started("n", 1, Some(restart.clone())));
        assert_eq!(current_attempt(&log, "n", 1), 2);
        // A reattach re-appends the payload it resumes: the attempt stays.
        log.push(started("n", 1, Some(restart)));
        assert_eq!(current_attempt(&log, "n", 1), 2);
        assert_eq!(next_attempt(&log, "n", 1), 3);
    }

    #[test]
    fn a_tentative_is_superseded_once_a_later_attempt_of_its_iteration_started() {
        let key = |attempt| AttemptKey::new("r", "n", 1, attempt);
        let mut log = vec![started("n", 1, Some(serde_json::json!({"attempt": 1})))];
        assert!(!superseded_in_log(&log, &key(1)));
        // A Relaunch after a Runner loss: attempt 2, maybe on another Runner.
        log.push(started("n", 1, Some(serde_json::json!({"attempt": 2}))));
        assert!(superseded_in_log(&log, &key(1)));
        assert!(!superseded_in_log(&log, &key(2)));
        // Another iteration's attempts never count.
        assert!(!superseded_in_log(&log, &AttemptKey::new("r", "n", 2, 1)));
    }

    #[test]
    fn an_iteration_is_settled_by_a_completion_after_its_last_start() {
        let mut completed = started("n", 1, None);
        completed.kind = EventKind::NodeCompleted;
        let mut log = vec![started("n", 1, None)];
        assert!(!settled_in_log(&log, "n", 1));
        log.push(completed);
        assert!(settled_in_log(&log, "n", 1));
        // A restart opens a new attempt the completion did not settle.
        log.push(started("n", 1, Some(serde_json::json!({"attempt": 2}))));
        assert!(!settled_in_log(&log, "n", 1));
        assert!(!settled_in_log(&log, "n", 2));
    }

    #[test]
    fn each_iteration_counts_its_own_attempts() {
        let log = vec![
            started("n", 1, Some(serde_json::json!({"attempt": 1}))),
            started("n", 1, Some(serde_json::json!({"attempt": 2}))),
            started("m", 1, None),
        ];
        assert_eq!(next_attempt(&log, "n", 2), 1);
        assert_eq!(
            current_key(&log, "r", "n", 1),
            AttemptKey::new("r", "n", 1, 2)
        );
        assert_eq!(current_attempt(&log, "m", 1), 1);
        assert_eq!(current_attempt(&log, "x", 1), 1);
    }
}
