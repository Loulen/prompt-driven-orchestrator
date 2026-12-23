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
    use pdo_harness::probes::CLAUDE_DIALOGS;

    use super::*;
    use crate::domain::journal::{at as minute, events};
    use crate::domain::projection::project;

    const ASKED: &str = "> node_awaiting_user a#1 {\"cause\": \"harness_dialog\"}";
    const LEFT: &str = "> node_resumed a#1 {\"source\": \"harness_dialog_answered\"}";
    const TYPED: &str = "> node_resumed a#1 {\"source\": \"pty_enter\"}";
    const ANOTHER: &str = "> node_awaiting_user a#1 {\"cause\": \"declared\"}";

    /// The log of a Run whose first event is at minute 0, its node `a` started at minute 1.
    fn log(then: &[&str]) -> Vec<Event> {
        let start = "> run_started\n> node_started a#1 {\"attempt\": 1}";
        events(&[&[start], then].concat().join("\n"))
    }

    /// What the watch does of attempt 1 of `a`: its dialog on screen, then not, while it starts and
    /// after. Left open: an item of a collection that asks once the next item started.
    #[test]
    fn a_dialog_is_declared_once_and_lifted_when_it_leaves_the_screen() {
        use DialogStep::*;
        let dialog = &CLAUDE_DIALOGS[0];
        let again = "> node_started a#1 {\"attempt\": 2}";
        for (then, expected) in [
            (vec![], [Declare(dialog), Declare(dialog), Keep, Done]),
            (vec![ASKED], [Keep, Keep, Lift, Lift]),
            (vec![ASKED, LEFT], [Done; 4]),
            (vec![ASKED, TYPED], [Done; 4]),
            (vec![ANOTHER], [Keep, Done, Keep, Done]),
            (vec!["> node_completed a#1"], [Done; 4]),
            (vec![again], [Done; 4]),
            (
                vec!["> node_completed a#1", "> node_started a#2"],
                [Done; 4],
            ),
        ] {
            let events = log(&then);
            let facts = dialog_facts(&events, &project(&events).unwrap(), "a", 1, 1);
            let steps = [
                (Some(dialog), true),
                (Some(dialog), false),
                (None, true),
                (None, false),
            ];
            let steps = steps.map(|(shown, starting)| next_step(&facts, shown, starting));
            assert_eq!(steps, expected, "{then:?}");
        }
        let events = log(&[ASKED, LEFT, again]);
        let facts = dialog_facts(&events, &project(&events).unwrap(), "a", 1, 2);
        assert_eq!(facts, DialogFacts::Running, "a new attempt may be asked");
    }

    /// A session that ends on its dialog, or just after, was closed by the answer.
    #[test]
    fn a_session_that_ends_after_its_dialog_died_of_something_else() {
        let summary = "Trust it?";
        let asked = format!(
            "> node_awaiting_user a#1 {{\"cause\": \"harness_dialog\", \"dialog\": {{\"summary\": \"{summary}\"}}}}"
        );
        let unsaid = "its harness asked a question at start";
        let again = "> node_started a#1";
        for (then, seconds, expected) in [
            (vec![asked.as_str()], 3600, Some(summary)),
            (vec![ASKED], 0, Some(unsaid)),
            (vec![&asked, LEFT], -1, Some(summary)),
            (vec![&asked, LEFT], 10, Some(summary)),
            (vec![&asked, LEFT], 11, None),
            (vec![&asked, again], 0, None),
            (vec![ANOTHER], 0, None),
            (vec![], 0, None),
        ] {
            let last = chrono::DateTime::parse_from_rfc3339(&minute(then.len() + 1)).unwrap();
            let ended = last + chrono::Duration::seconds(seconds);
            let ended = SystemTime::from(ended.with_timezone(&chrono::Utc));
            let exited = exited_on_dialog(&log(&then), "a", 1, ended);
            assert_eq!(exited.as_deref(), expected, "{then:?} {seconds}");
        }
    }
}
