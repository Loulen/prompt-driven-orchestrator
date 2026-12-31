//! Whether a Run left the provided Runner one of its nodes last ran on
//! (CORE-737), as its journal says it: the conversation of that node stayed
//! there, and the daemon's mirror is where it is read from then on.

use crate::domain::event::{Event, EventKind};
use crate::domain::last_session::last_session;

/// Why a Run left a Runner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// It was declared lost, and a relaunch moved the Run.
    RunnerLost,
    /// The Run was set aside, by a person or by the Drain of that Runner, and
    /// resumed on another one (ADR-0133).
    SetAside,
}

/// The Runner a node last ran on, that its Run left since.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Left {
    pub runner: String,
    pub why: Why,
}

/// The provided Runner the iteration `(node, iter)` last ran on, when its Run
/// is on another one now (`runner_now`, `None` for the embedded Runner), and
/// why it left. `None` when the Run is still there, or back there, and for a
/// node that last ran on the embedded Runner, or never.
///
/// A node runs on the Runner named by the last Affectation before its last
/// session started, not before its interruption: a node the Reprise could not
/// bring back is interrupted once the Run has moved, its conversation still
/// where it ran. A start given up (its harness missing) is no session: it
/// counts only when none ever ran.
pub fn left_since_it_ran(
    events: &[Event],
    node_id: &str,
    iter: i64,
    runner_now: Option<&str>,
) -> Option<Left> {
    let last_start = || {
        events.iter().rposition(|e| {
            e.kind == EventKind::NodeStarted
                && e.node_id.as_deref() == Some(node_id)
                && e.iter.unwrap_or(1) == iter
        })
    };
    let started = last_session(events, node_id, iter)
        .map(|last| last.started)
        .or_else(last_start)?;
    let assigned = |e: &&Event| e.kind == EventKind::RunAssigned;
    let ran_on = text(events[..started].iter().rev().find(assigned)?, "runner")?;
    if runner_now == Some(ran_on) {
        return None;
    }
    let moved = events[started..]
        .iter()
        .filter(assigned)
        .find(|e| text(e, "runner") != Some(ran_on))?;
    let why = match text(moved, "resumed_from") {
        Some(_) => Why::SetAside,
        None => Why::RunnerLost,
    };
    Some(Left {
        runner: ran_on.to_string(),
        why,
    })
}

/// The text `event` gives under `key`.
fn text<'a>(event: &'a Event, key: &str) -> Option<&'a str> {
    event.payload.as_ref()?.get(key)?.as_str()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ev(kind: EventKind, node: Option<&str>, payload: serde_json::Value) -> Event {
        Event {
            id: None,
            run_id: "r".into(),
            ts: "t".into(),
            kind,
            node_id: node.map(String::from),
            iter: node.map(|_| 1),
            payload: Some(payload),
        }
    }

    fn on(payload: serde_json::Value) -> Event {
        ev(EventKind::RunAssigned, None, payload)
    }

    fn started(node: &str) -> Event {
        ev(EventKind::NodeStarted, Some(node), json!({ "attempt": 1 }))
    }

    fn died(node: &str) -> Event {
        let payload = json!({ "reason_code": "session_died", "reason": "session_died: gone" });
        ev(EventKind::NodeInterrupted, Some(node), payload)
    }

    fn left(events: &[Event], runner_now: Option<&str>) -> Option<(String, Why)> {
        left_since_it_ran(events, "n", 1, runner_now).map(|left| (left.runner, left.why))
    }

    /// `n` ran on `r1`, where its session died, then `more`.
    fn died_on_r1_then(more: Vec<Event>) -> Vec<Event> {
        let mut events = vec![on(json!({ "runner": "r1" })), started("n"), died("n")];
        events.extend(more);
        events
    }

    #[test]
    fn a_run_still_on_the_runner_its_node_ran_on_left_nothing() {
        assert_eq!(left(&died_on_r1_then(vec![]), Some("r1")), None);
        // Lost, and not moved yet: a relaunch moves it, it has not left.
        let lost = on(json!({ "runner": "r1", "lost": "gone" }));
        assert_eq!(left(&died_on_r1_then(vec![lost]), Some("r1")), None);
    }

    #[test]
    fn a_run_set_aside_then_resumed_elsewhere_left_its_runner() {
        let aside = ev(EventKind::RunSetAside, None, json!({ "runner": "r1" }));
        let elsewhere = on(json!({ "runner": "r2", "resumed_from": "r1" }));
        let events = died_on_r1_then(vec![aside, elsewhere]);
        assert_eq!(
            left(&events, Some("r2")),
            Some(("r1".into(), Why::SetAside))
        );
        assert_eq!(left_since_it_ran(&events, "other", 1, Some("r2")), None);
        assert_eq!(left_since_it_ran(&events, "n", 2, Some("r2")), None);
    }

    #[test]
    fn a_run_back_on_the_runner_its_node_ran_on_left_nothing() {
        let same = on(json!({ "runner": "r1", "resumed_from": "r1" }));
        assert_eq!(left(&died_on_r1_then(vec![same]), Some("r1")), None);
        let there_and_back = died_on_r1_then(vec![
            on(json!({ "runner": "r2", "resumed_from": "r1" })),
            on(json!({ "runner": "r1", "resumed_from": "r2" })),
        ]);
        assert_eq!(left(&there_and_back, Some("r1")), None);
    }

    /// `n` died before the loss that made its sibling relaunch, which moved
    /// the Run: to another Runner, or to the embedded one.
    #[test]
    fn a_run_moved_by_the_relaunch_of_a_sibling_left_its_runner_for_its_loss() {
        for runner in [json!("r2"), json!(null)] {
            let events = died_on_r1_then(vec![
                on(json!({ "runner": "r1", "lost": "gone" })),
                on(json!({ "runner": runner, "relaunch_of": "r1" })),
                started("sibling"),
            ]);
            assert_eq!(
                left(&events, runner.as_str()),
                Some(("r1".into(), Why::RunnerLost))
            );
        }
    }

    #[test]
    fn a_node_that_never_ran_on_a_provided_runner_left_none() {
        assert_eq!(left(&[started("n"), died("n")], None), None);
        let embedded = on(json!({ "runner": null, "relaunch_of": "r1" }));
        assert_eq!(left(&[embedded, started("n")], None), None);
        assert_eq!(left(&[on(json!({ "runner": "r1" }))], Some("r1")), None);
    }

    #[test]
    fn a_node_started_again_where_its_run_moved_left_nothing_since() {
        let events = died_on_r1_then(vec![
            on(json!({ "runner": "r2", "resumed_from": "r1" })),
            started("n"),
            died("n"),
        ]);
        assert_eq!(left(&events, Some("r2")), None);
    }

    /// Its Reprise failed: interrupted on `r2`, it never ran there.
    #[test]
    fn a_node_the_reprise_could_not_bring_back_still_left_the_runner_it_ran_on() {
        let events = [
            on(json!({ "runner": "r1" })),
            started("n"),
            on(json!({ "runner": "r2", "resumed_from": "r1" })),
            ev(
                EventKind::NodeInterrupted,
                Some("n"),
                json!({ "reason_code": "resume_failed" }),
            ),
        ];
        assert_eq!(
            left(&events, Some("r2")),
            Some(("r1".into(), Why::SetAside))
        );
    }

    /// Its Reprise started it on `r2`, where its session could not start
    /// (CORE-763).
    #[test]
    fn a_node_started_where_its_session_could_not_run_still_left_the_runner_it_ran_on() {
        let missing = json!({ "reason_code": "harness_binary_missing" });
        let events = died_on_r1_then(vec![
            on(json!({ "runner": "r2", "resumed_from": "r1" })),
            started("n"),
            ev(EventKind::NodeInterrupted, Some("n"), missing.clone()),
        ]);
        assert_eq!(
            left(&events, Some("r2")),
            Some(("r1".into(), Why::SetAside))
        );
        // No session ever ran: it left the Runner of its last start.
        let events = [
            on(json!({ "runner": "r1" })),
            started("n"),
            ev(EventKind::NodeInterrupted, Some("n"), missing),
            on(json!({ "runner": "r2", "resumed_from": "r1" })),
        ];
        assert_eq!(
            left(&events, Some("r2")),
            Some(("r1".into(), Why::SetAside))
        );
    }
}
