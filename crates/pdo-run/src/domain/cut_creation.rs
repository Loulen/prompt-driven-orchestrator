//! A creation the stop of the daemon cut: its `RunStarted` is written, the
//! first of its nodes never started, or was only reserved. The next daemon
//! finishes it (`application::cut_creation`).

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

/// [`is_cut`], or it would be once the Run is resumed from its pause. Never a
/// Run de session: one that did not start is over, and who opened it opens it
/// again.
pub fn is_unfinished(events: &[Event], run: &RunState) -> bool {
    run.session.is_none()
        && matches!(run.status, RunStatus::Running | RunStatus::Paused)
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
    run.affectation.set_aside.is_none() && starts(events).is_empty()
}

/// The `NodeStarted` of `events`, but those given back since.
fn starts(events: &[Event]) -> Vec<&Event> {
    let mut starts: Vec<&Event> = Vec::new();
    for event in events {
        if event.kind == EventKind::NodeStarted {
            starts.push(event);
        } else if event.gives_back_a_start() {
            starts.retain(|start| start.node_id != event.node_id);
        }
    }
    starts
}

/// The `(node, lap)` pairs `run` only reserved, when its log says no more of
/// any of its nodes than one `NodeStarted` each: their sessions may never have
/// opened. Empty when none is, or when one node went further. The log cannot
/// say more: whether they opened is `application::unopened_start`'s.
pub fn only_reserved(events: &[Event], run: &RunState) -> Vec<(String, i64)> {
    let statuses = [
        NodeStatus::Running,
        NodeStatus::Waiting,
        NodeStatus::Skipped,
    ];
    if !matches!(run.status, RunStatus::Running | RunStatus::Paused)
        || run.affectation.set_aside.is_some()
        || !run.nodes.values().all(|n| statuses.contains(&n.status))
    {
        return Vec::new();
    }
    let starts = starts(events);
    let mut laps: Vec<(String, i64)> = Vec::new();
    for start in &starts {
        let Some(node_id) = start.node_id.clone() else {
            return Vec::new();
        };
        let lap = (node_id, start.iter.unwrap_or(1));
        // Another agent took the lap over, or the node said something since.
        let went_on = events
            .iter()
            .rev()
            .take_while(|e| !std::ptr::eq(*e, *start))
            .any(|e| e.node_id == start.node_id && e.kind != EventKind::NodeStarted);
        if went_on || laps.contains(&lap) {
            return Vec::new();
        }
        laps.push(lap);
    }
    laps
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
                // Given back since: it had been asked for before.
                | EventKind::NodeStarted
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::event::SESSION_OPENED;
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
    fn a_node_only_reserved_is_told_from_one_that_went_further() {
        let reserved = |kinds: &[(EventKind, Option<&str>)]| {
            let events = log(kinds);
            only_reserved(&events, &project(&events).unwrap())
        };
        let started = |node| (EventKind::NodeStarted, Some(node));
        let lap = |node: &str| (node.to_string(), 1);
        assert_eq!(reserved(&[started("a")]), [lap("a")]);
        assert_eq!(
            reserved(&[started("a"), started("b")]),
            [lap("a"), lap("b")]
        );
        assert_eq!(
            reserved(&[(EventKind::NodeWaiting, Some("a")), started("a")]),
            [lap("a")]
        );
        assert_eq!(
            reserved(&[started("a"), (EventKind::RunPaused, None)]),
            [lap("a")]
        );
        assert!(reserved(&[]).is_empty());
        for further in [
            started("a"),
            (EventKind::NodeAwaitingUser, Some("a")),
            (EventKind::NodeTyped, Some("a")),
            (EventKind::NodeInterrupted, Some("a")),
            (EventKind::NodeStopped, Some("a")),
            (EventKind::RunFailed, None),
        ] {
            let kinds = [started("b"), started("a"), further.clone()];
            assert!(reserved(&kinds).is_empty(), "{further:?}");
        }
    }

    /// Its start given back, the Run is a cut creation again, whose Runner was
    /// already asked for; started since, it no longer is.
    #[test]
    fn a_start_given_back_leaves_the_run_as_before_it() {
        let mut events = log(&[
            (EventKind::NodeStarted, Some("a")),
            (EventKind::NodeInvalidated, Some("a")),
        ]);
        events[2].payload = Some(serde_json::json!({ SESSION_OPENED: false }));
        let run = project(&events).unwrap();
        assert!(is_cut(&events, &run) && is_placed(&events));
        assert!(only_reserved(&events, &run).is_empty());
        assert!(run.nodes.is_empty());
        assert_eq!(run.sessions_spawned, 0);
        assert_eq!(crate::domain::attempt::next_attempt(&events, "a", 1), 1);

        events.push(log(&[(EventKind::NodeStarted, Some("a"))]).remove(1));
        let run = project(&events).unwrap();
        assert!(!is_cut(&events, &run));
        assert_eq!(only_reserved(&events, &run), [("a".to_string(), 1)]);
        assert_eq!(crate::domain::attempt::next_attempt(&events, "a", 1), 2);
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
