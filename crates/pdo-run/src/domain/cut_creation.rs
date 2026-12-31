//! A creation the stop of the daemon cut: its `RunStarted` is written, the
//! first of its nodes never started. The next daemon finishes it
//! (`application::cut_creation`).

use crate::domain::event::{Event, EventKind};
use crate::domain::state::{NodeStatus, RunState, RunStatus};

/// Whether the creation of `run`, whose log is `events`, stopped before its
/// first node: `Running`, and no node of it ever started. A node skipped on
/// the way does not count: no branch reaches it. A Run paused, ended, waiting
/// for a place or for its user, being prepared or set aside is not one, nor is
/// one whose first node waits for a session slot.
pub fn is_cut(events: &[Event], run: &RunState) -> bool {
    run.status == RunStatus::Running && is_unfinished(events, run)
}

/// [`is_cut`], or it would be once the Run is resumed from its pause.
pub fn is_unfinished(events: &[Event], run: &RunState) -> bool {
    matches!(run.status, RunStatus::Running | RunStatus::Paused)
        && never_started(events, run)
        && run.nodes.values().all(|n| n.status == NodeStatus::Skipped)
}

/// Whether `run` went as far as asking a session slot for its first node, and
/// still waits for it.
pub fn waits_for_a_slot(events: &[Event], run: &RunState) -> bool {
    run.status == RunStatus::Running
        && never_started(events, run)
        && run.nodes.values().any(|n| n.status == NodeStatus::Waiting)
}

fn never_started(events: &[Event], run: &RunState) -> bool {
    run.affectation.set_aside.is_none() && !events.iter().any(|e| e.kind == EventKind::NodeStarted)
}

/// Whether the log says the creation went past the call of the extensions and
/// the Affectation: only the launch was left. A log that does not may have
/// stopped before either, or right after.
pub fn is_placed(events: &[Event]) -> bool {
    events.iter().any(|e| {
        matches!(
            e.kind,
            EventKind::RunAssigned
                | EventKind::RunPreparing
                | EventKind::RunWaitingForRunner
                | EventKind::SandboxPrepStarted
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::projection::project;

    fn log(kinds: &[(EventKind, Option<&str>)]) -> Vec<Event> {
        let started = (EventKind::RunStarted, None);
        std::iter::once(&started)
            .chain(kinds)
            .map(|(kind, node)| Event {
                id: None,
                run_id: "r".into(),
                ts: "2026-12-31T12:00:00.000Z".into(),
                kind: kind.clone(),
                node_id: node.map(String::from),
                iter: node.map(|_| 1),
                payload: match kind {
                    EventKind::RunStarted => Some(serde_json::json!({ "pipeline_name": "p" })),
                    // No branch reaches it.
                    EventKind::NodeCompleted => Some(serde_json::json!({
                        "source": crate::domain::state::AUTO_SKIP_UNREACHABLE_SOURCE,
                        "skipped": true,
                    })),
                    _ => None,
                },
            })
            .collect()
    }

    fn cut(kinds: &[(EventKind, Option<&str>)]) -> bool {
        let events = log(kinds);
        is_cut(&events, &project(&events).unwrap())
    }

    #[test]
    fn a_run_that_never_started_a_node_is_cut_wherever_its_creation_stopped() {
        assert!(cut(&[]));
        assert!(cut(&[(EventKind::SandboxPrepStarted, None)]));
        assert!(cut(&[
            (EventKind::SandboxPrepStarted, None),
            (EventKind::SandboxPrepReady, None),
        ]));
        assert!(cut(&[(EventKind::NodeCompleted, Some("a"))]));
        assert!(cut(&[
            (EventKind::RunPaused, None),
            (EventKind::RunResumed, None),
        ]));
    }

    #[test]
    fn a_run_stopped_waiting_or_started_is_not() {
        for kind in [
            EventKind::RunPaused,
            EventKind::RunCompleted,
            EventKind::RunFailed,
            EventKind::RunHalted,
            EventKind::RunArchived,
            EventKind::RunInterrupted,
            EventKind::RunWaitingForRunner,
        ] {
            let events = log(&[(kind.clone(), None)]);
            let run = project(&events).unwrap();
            assert!(!is_cut(&events, &run), "{kind:?}");
            // Paused, it goes on once resumed.
            let unfinished = is_unfinished(&events, &run);
            assert_eq!(unfinished, kind == EventKind::RunPaused, "{kind:?}");
        }
        let waiting = log(&[(EventKind::NodeWaiting, Some("a"))]);
        let run = project(&waiting).unwrap();
        assert!(!is_cut(&waiting, &run) && waits_for_a_slot(&waiting, &run));
        assert!(!cut(&[(EventKind::NodeStarted, Some("a"))]));
        // A node started then reset by a Retry: the Run had left its creation.
        assert!(!cut(&[
            (EventKind::NodeStarted, Some("a")),
            (EventKind::NodeInvalidated, Some("a")),
        ]));
    }

    #[test]
    fn only_what_follows_the_affectation_says_it_was_given() {
        assert!(!is_placed(&log(&[])));
        assert!(!is_placed(&log(&[
            (EventKind::RunPaused, None),
            (EventKind::RunResumed, None),
        ])));
        assert!(is_placed(&log(&[(EventKind::SandboxPrepStarted, None)])));
        assert!(is_placed(&log(&[(EventKind::RunAssigned, None)])));
    }
}
