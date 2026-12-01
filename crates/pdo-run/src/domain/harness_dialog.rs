//! A node blocked on its harness's dialog (CORE-400): the wait the core
//! declares when the node's terminal shows a dialog of its harness's table
//! ([`pdo_harness::probes::HarnessDialog`]), and lifts once the dialog is
//! gone from it. The core never answers it: the person does, in the terminal.
//!
//! One declaration per Tentative: once answered, a dialog still printed on the
//! screen (a terminal that does not redraw) declares nothing again.
//!
//! An answer may exit the harness (Claude Code's « 2 »): its session ends on
//! the dialog, and the node fails ([`exited_on_dialog`]), never interrupted as
//! a session that died under its work.

use std::time::{Duration, SystemTime};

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

/// The machine slug of a node whose harness exited on its dialog's answer.
pub const REASON_DIALOG_EXIT: &str = "harness_dialog_exit";

/// How long after the wait on its dialog lifted the end of a session is still
/// its harness exiting on the answer: the answer takes the dialog off the
/// screen (the watch lifts the wait) a moment before the harness exits.
pub const EXIT_ON_ANSWER: Duration = Duration::from_secs(10);

/// The dialog (its one-clause summary) the harness of `(node_id, iter)` exited
/// on, its session ended at `ended_at`: the Tentative still waits on it, or
/// its wait lifted less than [`EXIT_ON_ANSWER`] before. `None`: the session
/// died under its work, an incident.
pub fn exited_on_dialog(
    events: &[Event],
    node_id: &str,
    iter: i64,
    ended_at: SystemTime,
) -> Option<String> {
    enum Wait {
        None,
        Open(String),
        Lifted(String, Option<SystemTime>),
    }
    let wait = events
        .iter()
        .filter(|e| e.node_id.as_deref() == Some(node_id) && e.iter.unwrap_or(1) == iter)
        .fold(Wait::None, |wait, e| match (&e.kind, wait) {
            (EventKind::NodeStarted, _) => Wait::None,
            (EventKind::NodeAwaitingUser, _) => dialog_summary(e).map_or(Wait::None, Wait::Open),
            (EventKind::NodeResumed, Wait::Open(summary)) => Wait::Lifted(summary, at(&e.ts)),
            (_, wait) => wait,
        });
    match wait {
        Wait::Open(summary) => Some(summary),
        Wait::Lifted(summary, Some(lifted))
            if ended_at
                .duration_since(lifted)
                .map_or(true, |d| d <= EXIT_ON_ANSWER) =>
        {
            Some(summary)
        }
        _ => None,
    }
}

/// The summary of the dialog a `NodeAwaitingUser` declared a wait on, if its
/// cause is a harness's dialog.
fn dialog_summary(e: &Event) -> Option<String> {
    let payload = e.payload.as_ref()?;
    if payload.get("cause").and_then(|c| c.as_str()) != Some(AWAITING_CAUSE_HARNESS_DIALOG) {
        return None;
    }
    Some(
        payload
            .pointer("/dialog/summary")
            .and_then(|s| s.as_str())
            .unwrap_or("its harness asked a question at start")
            .to_string(),
    )
}

fn at(ts: &str) -> Option<SystemTime> {
    chrono::DateTime::parse_from_rfc3339(ts)
        .ok()
        .map(|t| t.with_timezone(&chrono::Utc).into())
}

/// The events of `(node_id, iter)` of `run_id`, its harness exited on the
/// dialog `summary` says: the node fails, saying what was asked and how to be
/// asked again; the Run parks on its user with the same words, as every
/// runtime give-up does (ADR-0049).
pub fn dialog_exit_events(run_id: &str, node_id: &str, iter: i64, summary: &str) -> [Event; 2] {
    let told = format!("{summary}, and the answer exited it · restart the node to be asked again");
    let event = |kind, node: Option<&str>, payload| Event {
        id: None,
        run_id: run_id.to_string(),
        ts: pdo_kernel::clock::now_iso(),
        kind,
        node_id: node.map(String::from),
        iter: node.map(|_| iter),
        payload: Some(payload),
    };
    [
        event(
            EventKind::NodeFailed,
            Some(node_id),
            serde_json::json!({
                "reason": format!("{REASON_DIALOG_EXIT}: {told}"),
                "reason_code": REASON_DIALOG_EXIT,
            }),
        ),
        event(
            EventKind::RunInterrupted,
            None,
            crate::domain::projection::interrupt_payload(
                REASON_DIALOG_EXIT,
                format!("{REASON_DIALOG_EXIT}: {node_id}: {told}"),
            ),
        ),
    ]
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

    fn at_secs(ts: &str) -> SystemTime {
        at(ts).unwrap()
    }

    fn resumed_at(ts: &str) -> Event {
        let mut e = event(
            EventKind::NodeResumed,
            Some(serde_json::json!({ "source": SOURCE_DIALOG_ANSWERED })),
        );
        e.ts = ts.into();
        e
    }

    #[test]
    fn a_session_ending_on_its_dialog_exited_on_it() {
        let summary = "Claude Code asks to trust your organization's managed settings";
        let end = at_secs("2026-12-01T00:00:30Z");
        // Still waiting: the answer exited the harness.
        let events = log(vec![declared()]);
        assert_eq!(
            exited_on_dialog(&events, "n", 1, end).as_deref(),
            Some(summary)
        );
        // The dialog left the screen just before the harness exited.
        let events = log(vec![declared(), resumed_at("2026-12-01T00:00:25Z")]);
        assert_eq!(
            exited_on_dialog(&events, "n", 1, end).as_deref(),
            Some(summary)
        );
    }

    #[test]
    fn a_session_dying_under_its_work_did_not_exit_on_a_dialog() {
        let end = at_secs("2026-12-01T00:10:00Z");
        // Answered long before: the harness worked, then died.
        let events = log(vec![declared(), resumed_at("2026-12-01T00:00:25Z")]);
        assert_eq!(exited_on_dialog(&events, "n", 1, end), None);
        // No dialog at all, or another cause of wait.
        assert_eq!(exited_on_dialog(&log(vec![]), "n", 1, end), None);
        let question = event(
            EventKind::NodeAwaitingUser,
            Some(serde_json::json!({ "cause": "declared", "message": "Colour?" })),
        );
        assert_eq!(exited_on_dialog(&log(vec![question]), "n", 1, end), None);
        // A dialog of an older Tentative says nothing of the restarted one.
        let events = log(vec![declared(), started(2)]);
        assert_eq!(exited_on_dialog(&events, "n", 1, end), None);
    }

    #[test]
    fn the_exit_on_a_dialog_fails_the_node_and_parks_the_run_saying_what_was_asked() {
        let summary = "Claude Code asks to trust your organization's managed settings";
        let mut events = log(vec![declared()]);
        events.extend(dialog_exit_events("r", "n", 1, summary));
        let run = project(&events).unwrap();
        let node = &run.nodes["n"];
        assert_eq!(node.status, NodeStatus::Failed);
        assert_eq!(
            node.failure_reason.as_deref(),
            Some(
                "harness_dialog_exit: Claude Code asks to trust your organization's managed \
                 settings, and the answer exited it · restart the node to be asked again"
            )
        );
        assert_eq!(run.status, crate::domain::state::RunStatus::AwaitingUser);
        assert_eq!(
            run.awaiting_reason_code.as_deref(),
            Some(REASON_DIALOG_EXIT)
        );
        assert_eq!(
            run.awaiting_reason.as_deref(),
            Some(
                "harness_dialog_exit: n: Claude Code asks to trust your organization's managed \
                 settings, and the answer exited it · restart the node to be asked again"
            )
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
