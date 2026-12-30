//! The loss of a provided Runner, as a Run's journal says it (CORE-388): the
//! Runner a Run was declared lost on, and whether an iteration was
//! interrupted by that loss.

use crate::domain::event::{Event, EventKind};

/// The machine reason of a node interrupted because its Runner was lost.
pub const RUNNER_LOST: &str = "runner_lost";

/// The machine reason of a node whose launch got no answer from its Runner
/// (its link closed): that Runner may be lost, its provider says so. Until
/// then nothing is lost; once it does, the node was lost with it.
pub const RUNNER_UNREACHABLE: &str = "runner_unreachable";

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
/// Runner was lost: its conversation stayed there, no re-attach. A launch that
/// Runner left unanswered counts once it is declared lost.
pub fn iteration_lost_its_runner(events: &[Event], node_id: &str, iter: i64) -> bool {
    let Some(at) = last_interruption(events, node_id, iter) else {
        return false;
    };
    match text(&events[at], "reason_code") {
        Some(RUNNER_LOST) => true,
        Some(RUNNER_UNREACHABLE) => loss_behind(events, at).is_some(),
        _ => false,
    }
}

/// Why the iteration `(node, iter)` was last interrupted, as people read it:
/// the reason its interruption gives or, for a launch its Runner left
/// unanswered, the loss of that Runner once declared.
pub fn interruption_reason(events: &[Event], node_id: &str, iter: i64) -> Option<String> {
    let at = last_interruption(events, node_id, iter)?;
    if text(&events[at], "reason_code") == Some(RUNNER_UNREACHABLE) {
        if let Some(lost) = loss_behind(events, at) {
            let runner = text(lost, "runner_name").or_else(|| text(lost, "runner"));
            let detail = text(lost, "lost").unwrap_or_default();
            return Some(lost_reason(runner.unwrap_or_default(), detail));
        }
    }
    text(&events[at], "reason").map(String::from)
}

/// The reason of a node interrupted by the loss of the Runner people read as
/// `runner`, declared for `detail`.
pub fn lost_reason(runner: &str, detail: &str) -> String {
    format!(
        "{RUNNER_LOST}: the Runner {runner} was declared lost by its provider ({detail}); \
         relaunch the node to resume it from its last turn end, on the Runner its provider \
         gives the Run"
    )
}

/// Where `events` last interrupt the iteration `(node, iter)`.
fn last_interruption(events: &[Event], node_id: &str, iter: i64) -> Option<usize> {
    events.iter().rposition(|e| {
        e.kind == EventKind::NodeInterrupted
            && e.node_id.as_deref() == Some(node_id)
            && e.iter.unwrap_or(1) == iter
    })
}

/// The loss (its `RunAssigned`) of the Runner that `events[at]` found
/// unreachable: already recorded then, or the next thing recorded of the
/// Run's Affectation. A Run that moved first did not lose it.
fn loss_behind(events: &[Event], at: usize) -> Option<&Event> {
    let assigned = |e: &&Event| e.kind == EventKind::RunAssigned;
    let in_force = events[..at].iter().rev().find(assigned);
    let next = events[at + 1..].iter().find(assigned);
    let mut around = in_force.into_iter().chain(next);
    around.find(|e| text(e, "lost").is_some())
}

/// The text `event` gives under `key`.
fn text<'a>(event: &'a Event, key: &str) -> Option<&'a str> {
    event.payload.as_ref()?.get(key)?.as_str()
}

/// The Runner the iteration `(node, iter)` was on when it was interrupted by
/// that Runner's loss: the one the last Affectation before it named.
pub fn runner_lost_by(events: &[Event], node_id: &str, iter: i64) -> Option<String> {
    let lost_at = last_interruption(events, node_id, iter)?;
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

/// Whether a relaunch of `(node_id, iter)` that waited for its Run's turn must give
/// up (CORE-502): the Run did not move (`moved` false, no loss left since its
/// last Affectation) and its journal, read now, has that lap holding a
/// session again. Its Runner came back meanwhile and reattached it;
/// relaunching it would stop the session it just got back.
pub fn came_back_meanwhile(moved: bool, now: &[Event], node_id: &str, iter: i64) -> bool {
    !moved
        && crate::domain::projection::project(now)
            .and_then(|run| run.nodes.get(node_id).map(|n| n.lap_is_at_work(iter)))
            .unwrap_or(false)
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

    /// The launch of `n` was left unanswered by `r1`; its loss is recorded
    /// after that, or before when the node had not started.
    #[test]
    fn a_launch_its_runner_left_unanswered_is_lost_once_that_runner_is() {
        let on = |payload| ev(EventKind::RunAssigned, payload);
        let assigned = on(serde_json::json!({ "runner": "r1" }));
        let lost = on(serde_json::json!({
            "runner": "r1", "runner_name": "Box 1", "lost": "its process exited",
        }));
        let moved = on(serde_json::json!({ "runner": "r2", "relaunch_of": "r1" }));
        let gone = |code: &str| {
            let reason = format!("{code}: the link closed");
            ev(EventKind::NodeInterrupted, interrupt_payload(code, reason))
        };
        let unanswered = gone(RUNNER_UNREACHABLE);
        let is_lost = |events: &[Event]| iteration_lost_its_runner(events, "n", 1);
        let reason = |events: &[Event]| interruption_reason(events, "n", 1).unwrap();

        let undeclared = [assigned.clone(), unanswered.clone()];
        assert!(!is_lost(&undeclared));
        assert_eq!(reason(&undeclared), "runner_unreachable: the link closed");
        for log in [
            vec![assigned.clone(), unanswered.clone(), lost.clone()],
            vec![assigned.clone(), lost.clone(), unanswered.clone()],
            // Still so once the Run moved, or its Runner came back.
            vec![
                assigned.clone(),
                unanswered.clone(),
                lost.clone(),
                moved.clone(),
            ],
        ] {
            assert!(is_lost(&log), "{log:?}");
            let told = "runner_lost: the Runner Box 1 was declared lost by its provider \
                        (its process exited)";
            assert!(reason(&log).starts_with(told), "{}", reason(&log));
        }
        // It moved without a loss; what `r2` does later is not its concern.
        let r2_lost = on(serde_json::json!({ "runner": "r2", "lost": "gone" }));
        let later = [assigned.clone(), unanswered, moved, r2_lost];
        assert!(!is_lost(&later));
        // A launch that failed for another reason was not lost.
        assert!(!is_lost(&[assigned, gone("spawn_aborted"), lost]));
    }

    /// The journal of a Run on `r1` whose node `n` was interrupted by the
    /// loss of `r1`, then `more`.
    fn lost_then(more: Vec<Event>) -> Vec<Event> {
        let mut started = ev(
            EventKind::RunStarted,
            serde_json::json!({ "pipeline": "p" }),
        );
        started.node_id = None;
        let mut assigned = ev(
            EventKind::RunAssigned,
            serde_json::json!({ "runner": "r1", "workspace_root": "/r1" }),
        );
        assigned.node_id = None;
        let mut events = vec![
            started,
            assigned,
            ev(EventKind::NodeStarted, serde_json::json!({ "attempt": 1 })),
            ev(
                EventKind::NodeInterrupted,
                interrupt_payload(RUNNER_LOST, "runner_lost: gone"),
            ),
        ];
        events.extend(more);
        events
    }

    #[test]
    fn a_relaunch_that_finds_its_node_reattached_meanwhile_gives_up() {
        let mut back = ev(
            EventKind::RunAssigned,
            serde_json::json!({ "runner": "r1", "workspace_root": "/r1", "back": true }),
        );
        back.node_id = None;
        let reattached = lost_then(vec![
            back,
            ev(EventKind::NodeStarted, serde_json::json!({ "attempt": 1 })),
        ]);
        assert!(came_back_meanwhile(false, &reattached, "n", 1));
        // The Run moved: the relaunch goes on, whatever the journal says.
        assert!(!came_back_meanwhile(true, &reattached, "n", 1));
        // Still interrupted: nothing came back, the relaunch goes on.
        assert!(!came_back_meanwhile(false, &lost_then(vec![]), "n", 1));
        assert!(!came_back_meanwhile(false, &reattached, "other", 1));
        assert!(!came_back_meanwhile(false, &[], "n", 1));
    }
}
