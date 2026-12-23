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
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::domain::journal::events;

    /// A launch opens the next attempt of its lap, a session taken up again keeps its own, and a log
    /// from before attempts were written reads 1. A completion settles the attempt it follows.
    #[test]
    fn the_attempts_of_a_lap() {
        let log = [
            ("run_started", 1, 1, false),
            (r#"node_started n#1 {"harness": "claude"}"#, 1, 2, false),
            (r#"node_started n#1 {"attempt": 0}"#, 1, 2, false),
            (r#"node_started n#1 {"attempt": 2}"#, 2, 3, false),
            (r#"node_started n#1 {"attempt": 2}"#, 2, 3, false),
            ("node_auto_completed n#1", 2, 3, true),
            (r#"node_started n#2 {"attempt": 7}"#, 2, 3, true),
            (r#"node_started m#1 {"attempt": 7}"#, 2, 3, true),
            (r#"node_started n#1 {"attempt": 3}"#, 3, 4, false),
            ("node_completed m#1", 3, 4, false),
            ("node_interrupted n#1", 3, 4, false),
            ("node_completed n", 3, 4, true),
        ];
        let journal = log.map(|(event, ..)| format!("> {event}\n")).concat();
        let events = events(&journal);
        let read = std::array::from_fn(|last| {
            let events = &events[..=last];
            let current = current_attempt(events, "n", 1);
            let key = current_key(events, "run-1", "n", 1);
            assert_eq!(key, AttemptKey::new("run-1", "n", 1, current));
            let before = AttemptKey::new("run-1", "n", 1, current - 1);
            assert!(superseded_in_log(events, &before) && !superseded_in_log(events, &key));
            let next = next_attempt(events, "n", 1);
            (log[last].0, current, next, settled_in_log(events, "n", 1))
        });
        assert_eq!(read, log);
    }
}
