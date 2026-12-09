//! The loss of a provided Runner, as a Run's journal says it (CORE-388): the
//! Runner a Run was declared lost on, and whether an iteration was
//! interrupted by that loss.

use crate::domain::event::{Event, EventKind};

/// The machine reason of a node interrupted because its Runner was lost.
pub const RUNNER_LOST: &str = "runner_lost";

/// The Runner a Run was on when it was declared lost (or one of its nodes
/// interrupted as lost), if no Affectation came after: what a relaunch moves
/// the Run away from.
pub fn runner_lost_since_assignment(events: &[Event]) -> Option<String> {
    let mut runner: Option<String> = None;
    let mut lost = false;
    for event in events {
        match event.kind {
            EventKind::RunAssigned => {
                let payload = event.payload.as_ref();
                runner = payload
                    .and_then(|p| p.get("runner"))
                    .and_then(|v| v.as_str())
                    .map(String::from);
                // `lost`: the Runner it names was declared lost.
                lost = payload.is_some_and(|p| p.get("lost").is_some_and(|l| !l.is_null()));
            }
            EventKind::NodeInterrupted => {
                let code = event
                    .payload
                    .as_ref()
                    .and_then(|p| p.get("reason_code"))
                    .and_then(|v| v.as_str());
                if code == Some(RUNNER_LOST) {
                    lost = true;
                }
            }
            _ => {}
        }
    }
    if lost {
        runner
    } else {
        None
    }
}

/// Whether the iteration `(node, iter)` was last interrupted because its
/// Runner was lost: its conversation stayed there, no re-attach.
pub fn iteration_lost_its_runner(events: &[Event], node_id: &str, iter: i64) -> bool {
    events
        .iter()
        .rev()
        .find(|e| {
            e.kind == EventKind::NodeInterrupted
                && e.node_id.as_deref() == Some(node_id)
                && e.iter.unwrap_or(1) == iter
        })
        .and_then(|e| e.payload.as_ref())
        .and_then(|p| p.get("reason_code"))
        .and_then(|v| v.as_str())
        == Some(RUNNER_LOST)
}

/// The Runner the iteration `(node, iter)` was on when it was interrupted by
/// that Runner's loss: the one the last Affectation before it named.
pub fn runner_lost_by(events: &[Event], node_id: &str, iter: i64) -> Option<String> {
    let lost_at = events.iter().rposition(|e| {
        e.kind == EventKind::NodeInterrupted
            && e.node_id.as_deref() == Some(node_id)
            && e.iter.unwrap_or(1) == iter
    })?;
    events[..lost_at]
        .iter()
        .rev()
        .find(|e| e.kind == EventKind::RunAssigned)?
        .payload
        .as_ref()?
        .get("runner")?
        .as_str()
        .map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::projection::interrupt_payload;

    fn ev(kind: EventKind, payload: serde_json::Value) -> Event {
        Event {
            id: None,
            run_id: "r".into(),
            ts: "t".into(),
            kind,
            node_id: Some("n".into()),
            iter: Some(1),
            payload: Some(payload),
        }
    }

    #[test]
    fn a_runner_lost_after_its_affectation_is_what_a_relaunch_moves_away_from() {
        let assigned = ev(
            EventKind::RunAssigned,
            serde_json::json!({ "runner": "r1" }),
        );
        let lost = ev(
            EventKind::NodeInterrupted,
            interrupt_payload(RUNNER_LOST, "runner_lost: gone"),
        );
        assert_eq!(
            runner_lost_since_assignment(&[assigned.clone(), lost.clone()]).as_deref(),
            Some("r1")
        );
        let moved = ev(
            EventKind::RunAssigned,
            serde_json::json!({ "runner": null, "relaunch_of": "r1" }),
        );
        assert_eq!(
            runner_lost_since_assignment(&[assigned, lost.clone(), moved]),
            None
        );
        assert!(iteration_lost_its_runner(&[lost], "n", 1));
    }

    #[test]
    fn an_ordinary_interruption_moves_nothing() {
        let assigned = ev(
            EventKind::RunAssigned,
            serde_json::json!({ "runner": "r1" }),
        );
        let died = ev(
            EventKind::NodeInterrupted,
            interrupt_payload("session_died", "session_died: gone"),
        );
        assert_eq!(
            runner_lost_since_assignment(&[assigned, died.clone()]),
            None
        );
        assert!(!iteration_lost_its_runner(&[died], "n", 1));
    }

    #[test]
    fn the_runner_an_iteration_lost_is_the_one_assigned_before_its_interruption() {
        let on = |runner: &str| {
            ev(
                EventKind::RunAssigned,
                serde_json::json!({ "runner": runner }),
            )
        };
        let lost = ev(
            EventKind::NodeInterrupted,
            interrupt_payload(RUNNER_LOST, "runner_lost: gone"),
        );
        let events = [on("r1"), lost, on("r2")];
        assert_eq!(runner_lost_by(&events, "n", 1).as_deref(), Some("r1"));
        assert_eq!(runner_lost_by(&events, "other", 1), None);
    }
}
