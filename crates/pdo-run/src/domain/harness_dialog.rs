//! A node blocked on its harness's dialog (CORE-400): the wait the core
//! declares when the node's terminal shows a dialog of its harness's table
//! ([`pdo_harness::probes::HarnessDialog`]), and lifts once the dialog is
//! gone from it. The core never answers it: the person does, in the terminal.
//!
//! One declaration per Tentative: once answered, a dialog still printed on the
//! screen (a terminal that does not redraw) declares nothing again.

use pdo_harness::probes::HarnessDialog;

use crate::domain::event::{Event, EventKind};
use crate::domain::state::{NodeStatus, RunState, AWAITING_CAUSE_HARNESS_DIALOG};

/// The `source` of the `NodeResumed` written once the dialog left the screen.
pub const SOURCE_DIALOG_ANSWERED: &str = "harness_dialog_answered";

/// The payload of the `NodeAwaitingUser` that declares the wait on `dialog`.
pub fn awaiting_payload(dialog: &HarnessDialog) -> serde_json::Value {
    serde_json::json!({
        "cause": AWAITING_CAUSE_HARNESS_DIALOG,
        "message": dialog.text,
        "dialog": {
            "id": dialog.id,
            "title": dialog.title,
            "hint": dialog.hint,
            "summary": dialog.summary,
        },
    })
}

/// What a watched Tentative's node is, as far as its dialog cares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialogFacts {
    /// The node no longer runs this Tentative (settled, restarted, gone).
    Gone,
    /// It runs, and already declared a dialog wait in this Tentative.
    Answered,
    /// It runs, no dialog declared yet in this Tentative.
    Running,
    /// It waits on its harness's dialog.
    AwaitingDialog,
    /// It waits on something else (its agent's question, …).
    AwaitingOther,
}

/// What the watch does next for one Tentative.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogStep {
    /// Declare the wait on this dialog.
    Declare(&'static HarnessDialog),
    /// The dialog is answered: lift the wait.
    Lift,
    /// Look again at the next tick.
    Keep,
    /// Stop watching this Tentative.
    Done,
}

/// The next step of the watch of a Tentative whose node is `facts`, its
/// terminal showing `shown`; `starting`: the Tentative is still in the window
/// where its harness may show a dialog.
pub fn next_step(
    facts: &DialogFacts,
    shown: Option<&'static HarnessDialog>,
    starting: bool,
) -> DialogStep {
    match facts {
        DialogFacts::Gone | DialogFacts::Answered => DialogStep::Done,
        DialogFacts::AwaitingDialog if shown.is_some() => DialogStep::Keep,
        DialogFacts::AwaitingDialog => DialogStep::Lift,
        DialogFacts::Running => match shown {
            Some(dialog) => DialogStep::Declare(dialog),
            None if starting => DialogStep::Keep,
            None => DialogStep::Done,
        },
        DialogFacts::AwaitingOther if starting => DialogStep::Keep,
        DialogFacts::AwaitingOther => DialogStep::Done,
    }
}

/// The facts of Tentative `attempt` of `(node_id, iter)` in `run`, whose log
/// is `events`.
pub fn dialog_facts(
    events: &[Event],
    run: &RunState,
    node_id: &str,
    iter: i64,
    attempt: u32,
) -> DialogFacts {
    let Some(node) = run.nodes.get(node_id) else {
        return DialogFacts::Gone;
    };
    let status = node
        .iterations
        .iter()
        .find(|i| i.iter == iter)
        .map(|i| &i.status);
    if node.iter != iter
        || crate::domain::attempt::current_attempt(events, node_id, iter) != attempt
    {
        return DialogFacts::Gone;
    }
    match status {
        Some(NodeStatus::Running) if declared_in_tentative(events, node_id, iter) => {
            DialogFacts::Answered
        }
        Some(NodeStatus::Running) => DialogFacts::Running,
        Some(NodeStatus::AwaitingUser) => match &node.awaiting {
            Some(a) if a.cause == AWAITING_CAUSE_HARNESS_DIALOG => DialogFacts::AwaitingDialog,
            _ => DialogFacts::AwaitingOther,
        },
        _ => DialogFacts::Gone,
    }
}

/// Whether `(node_id, iter)` declared a dialog wait since its last start.
fn declared_in_tentative(events: &[Event], node_id: &str, iter: i64) -> bool {
    events
        .iter()
        .filter(|e| e.node_id.as_deref() == Some(node_id) && e.iter.unwrap_or(1) == iter)
        .fold(false, |declared, e| match e.kind {
            EventKind::NodeStarted => false,
            EventKind::NodeAwaitingUser => {
                declared
                    || e.payload
                        .as_ref()
                        .and_then(|p| p.get("cause"))
                        .and_then(|c| c.as_str())
                        == Some(AWAITING_CAUSE_HARNESS_DIALOG)
            }
            _ => declared,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::projection::project;
    use pdo_harness::probes::CLAUDE_DIALOGS;

    fn dialog() -> &'static HarnessDialog {
        &CLAUDE_DIALOGS[0]
    }

    fn event(kind: EventKind, payload: Option<serde_json::Value>) -> Event {
        let node = (kind != EventKind::RunStarted).then(|| "n".to_string());
        Event {
            id: None,
            run_id: "r".into(),
            ts: "2026-12-01T00:00:00Z".into(),
            kind,
            iter: node.as_ref().map(|_| 1),
            node_id: node,
            payload,
        }
    }

    fn started(attempt: u32) -> Event {
        event(
            EventKind::NodeStarted,
            Some(serde_json::json!({ "attempt": attempt })),
        )
    }

    fn log(tail: Vec<Event>) -> Vec<Event> {
        let mut events = vec![
            event(
                EventKind::RunStarted,
                Some(serde_json::json!({ "pipeline_name": "p" })),
            ),
            started(1),
        ];
        events.extend(tail);
        events
    }

    fn facts(events: &[Event], attempt: u32) -> DialogFacts {
        dialog_facts(events, &project(events).unwrap(), "n", 1, attempt)
    }

    fn declared() -> Event {
        event(
            EventKind::NodeAwaitingUser,
            Some(awaiting_payload(dialog())),
        )
    }

    #[test]
    fn a_running_node_showing_the_dialog_declares_the_wait() {
        let events = log(vec![]);
        assert_eq!(facts(&events, 1), DialogFacts::Running);
        assert_eq!(
            next_step(&DialogFacts::Running, Some(dialog()), true),
            DialogStep::Declare(dialog())
        );
    }

    #[test]
    fn a_node_without_the_dialog_is_left_alone_and_unwatched_once_started() {
        assert_eq!(
            next_step(&DialogFacts::Running, None, true),
            DialogStep::Keep
        );
        assert_eq!(
            next_step(&DialogFacts::Running, None, false),
            DialogStep::Done
        );
    }

    #[test]
    fn the_wait_lifts_once_the_dialog_left_the_screen() {
        let events = log(vec![declared()]);
        assert_eq!(facts(&events, 1), DialogFacts::AwaitingDialog);
        assert_eq!(
            next_step(&DialogFacts::AwaitingDialog, Some(dialog()), false),
            DialogStep::Keep
        );
        assert_eq!(
            next_step(&DialogFacts::AwaitingDialog, None, false),
            DialogStep::Lift
        );
    }

    #[test]
    fn an_answered_dialog_still_on_the_screen_declares_nothing_again() {
        let events = log(vec![
            declared(),
            event(
                EventKind::NodeResumed,
                Some(serde_json::json!({ "source": "pty_enter" })),
            ),
        ]);
        assert_eq!(facts(&events, 1), DialogFacts::Answered);
        assert_eq!(
            next_step(&DialogFacts::Answered, Some(dialog()), true),
            DialogStep::Done
        );
    }

    #[test]
    fn a_restarted_tentative_may_declare_again_and_the_old_one_is_gone() {
        let events = log(vec![
            declared(),
            event(
                EventKind::NodeResumed,
                Some(serde_json::json!({ "source": "pty_enter" })),
            ),
            started(2),
        ]);
        assert_eq!(facts(&events, 1), DialogFacts::Gone);
        assert_eq!(facts(&events, 2), DialogFacts::Running);
    }

    #[test]
    fn a_wait_of_another_cause_is_never_lifted_by_the_watch() {
        let events = log(vec![event(
            EventKind::NodeAwaitingUser,
            Some(serde_json::json!({ "cause": "declared", "message": "Colour?" })),
        )]);
        assert_eq!(facts(&events, 1), DialogFacts::AwaitingOther);
        assert_eq!(
            next_step(&DialogFacts::AwaitingOther, None, true),
            DialogStep::Keep
        );
        assert_eq!(
            next_step(&DialogFacts::AwaitingOther, None, false),
            DialogStep::Done
        );
    }

    #[test]
    fn a_settled_node_is_gone() {
        let events = log(vec![event(EventKind::NodeCompleted, None)]);
        assert_eq!(facts(&events, 1), DialogFacts::Gone);
    }

    #[test]
    fn the_declared_wait_carries_the_dialogs_words_to_the_node_and_the_run() {
        let run = project(&log(vec![declared()])).unwrap();
        let awaiting = run.nodes["n"].awaiting.as_ref().unwrap();
        assert_eq!(awaiting.cause, AWAITING_CAUSE_HARNESS_DIALOG);
        assert_eq!(
            awaiting.message.as_deref(),
            Some("Trust your organization's managed settings? Answer 1 (yes) or 2 (exit) in the terminal")
        );
        let shown = awaiting.dialog.as_ref().unwrap();
        assert_eq!(shown.title, "Claude Code is asking you");
        assert_eq!(
            shown.hint,
            "The node resumes as soon as you answer. 2 exits Claude Code: the node then fails."
        );
        // The Info tab's « Awaiting you »: not an incident.
        assert_eq!(run.awaiting_reason_code, None);
        assert_eq!(
            run.awaiting_reason.as_deref(),
            Some("n: Claude Code asks to trust your organization's managed settings · answer in the node's terminal")
        );
    }
}
