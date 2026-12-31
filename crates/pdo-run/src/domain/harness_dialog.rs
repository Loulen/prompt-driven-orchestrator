//! A node blocked on its harness's dialog (CORE-400): the wait the core
//! declares when the node's terminal shows a dialog of its harness's table
//! ([`pdo_harness::probes::HarnessDialog`]), and lifts once the dialog is
//! gone from it. The core never answers it: the person does, in the terminal.
//!
//! A dialog of the start is declared once per Tentative: once answered, one
//! still printed on the screen (a terminal that does not redraw) declares
//! nothing again. A question asked while the agent works (CORE-553) is declared
//! each time it stays on the screen for two readings in a row.
//!
//! An answer to a dialog of the start may exit the harness (Claude Code's
//! « 2 »): its session ends on the dialog, and the node fails
//! ([`exited_on_dialog`]), never interrupted as a session that died under its
//! work.
//!
//! A wait a resume of the session declared again (CORE-563) gives way to a
//! dialog: its harness asks before its agent reads anything, and no answer
//! reaches the agent meanwhile. The wait comes back once the dialog is answered.

use std::time::{Duration, SystemTime};

use pdo_harness::probes::{DialogMoment, HarnessDialog};
use pdo_runner::AttemptKey;

use crate::domain::declared_wait::{declares, wait_before_its_start, waits_since_before_its_start};
use crate::domain::event::{Event, EventKind};
use crate::domain::state::{NodeStatus, RunState, AWAITING_CAUSE_HARNESS_DIALOG};

/// The `source` of the `NodeResumed` written once the dialog left the screen.
pub const SOURCE_DIALOG_ANSWERED: &str = "harness_dialog_answered";

/// The payload of the `NodeAwaitingUser` that declares the wait on `dialog`.
/// `exits`: whether an answer may exit the harness, read by
/// [`exited_on_dialog`]; a log without it is of the dialogs that may.
pub fn awaiting_payload(dialog: &HarnessDialog) -> serde_json::Value {
    serde_json::json!({
        "cause": AWAITING_CAUSE_HARNESS_DIALOG,
        "message": dialog.text,
        "dialog": {
            "id": dialog.id,
            "title": dialog.title,
            "hint": dialog.hint,
            "summary": dialog.summary,
            "exits": dialog.moment == DialogMoment::Start,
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
/// died under its work, an incident; so did one that ends on a question whose
/// answers never exit the harness.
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
    let restored = wait_before_its_start(events, node_id, iter);
    let restores = |e: &Event| restored.as_ref().is_some_and(|wait| declares(e, wait));
    let wait = events
        .iter()
        .filter(|e| e.node_id.as_deref() == Some(node_id) && e.iter.unwrap_or(1) == iter)
        .fold(Wait::None, |wait, e| match (&e.kind, wait) {
            (EventKind::NodeStarted, _) => Wait::None,
            // The wait the dialog covered, back once it left the screen.
            (EventKind::NodeAwaitingUser, wait) if restores(e) => wait,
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
/// cause is a harness's dialog whose answer may exit it.
fn dialog_summary(e: &Event) -> Option<String> {
    let payload = e.payload.as_ref()?;
    if payload.get("cause").and_then(|c| c.as_str()) != Some(AWAITING_CAUSE_HARNESS_DIALOG) {
        return None;
    }
    if payload.pointer("/dialog/exits").and_then(|e| e.as_bool()) == Some(false) {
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
    /// It runs, or waits as before its session was resumed, and already
    /// declared a dialog wait in this Tentative.
    Answered,
    /// The same, no dialog declared yet in this Tentative.
    Running,
    /// It waits on a dialog its harness shows at that moment.
    AwaitingDialog(DialogMoment),
    /// It waits on something else (its agent's question, …).
    AwaitingOther,
}

/// What the watch reads on the terminal of a Tentative.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sight {
    /// The dialog on the screen.
    pub shown: Option<&'static HarnessDialog>,
    /// It was there at the reading before too: a question PDO's hook refuses
    /// (CORE-553) shows for an instant.
    pub twice: bool,
    /// The Tentative is still in the window where its harness may show a dialog
    /// of its start.
    pub starting: bool,
}

/// What the watch does next for one Tentative.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogStep {
    /// Declare the wait on this dialog.
    Declare(&'static HarnessDialog),
    /// The dialog is answered: lift the wait.
    Lift,
    /// Look again later.
    Keep,
    /// Stop watching this Tentative.
    Done,
}

/// The next step of the watch of a Tentative whose node is `facts`, its
/// terminal read as `sight`. A Tentative is watched as long as it is the
/// node's: its harness may ask at any time.
pub fn next_step(facts: &DialogFacts, sight: Sight) -> DialogStep {
    match facts {
        DialogFacts::Gone => DialogStep::Done,
        DialogFacts::AwaitingDialog(moment)
            if sight.shown.is_some_and(|dialog| dialog.moment == *moment) =>
        {
            DialogStep::Keep
        }
        DialogFacts::AwaitingDialog(_) => DialogStep::Lift,
        DialogFacts::Running | DialogFacts::Answered => match sight.shown {
            Some(dialog) if sight.declares(dialog, *facts == DialogFacts::Answered) => {
                DialogStep::Declare(dialog)
            }
            _ => DialogStep::Keep,
        },
        DialogFacts::AwaitingOther => DialogStep::Keep,
    }
}

impl Sight {
    /// Whether `dialog`, on the screen of a running node, is one to declare;
    /// `answered`: the Tentative already declared one.
    fn declares(&self, dialog: &HarnessDialog, answered: bool) -> bool {
        match dialog.moment {
            DialogMoment::Start => self.starting && !answered,
            DialogMoment::AnyTime => self.twice,
        }
    }

    /// Whether the Run's log may have something to say of a Tentative read as
    /// `self`, no wait of its dialog known: a dialog that could be declared.
    /// Otherwise the log is not read.
    pub fn worth_the_log(&self) -> bool {
        self.shown
            .is_some_and(|dialog| self.declares(dialog, false))
    }
}

/// The facts of the Tentative `key` in `run`, whose log is `events` and whose
/// node runs on `harness`.
pub fn dialog_facts(
    events: &[Event],
    run: &RunState,
    key: &AttemptKey,
    harness: &str,
) -> DialogFacts {
    let (node_id, iter) = (key.node_id.as_str(), key.iter);
    let Some(node) = run.nodes.get(node_id) else {
        return DialogFacts::Gone;
    };
    let status = node
        .iterations
        .iter()
        .find(|i| i.iter == iter)
        .map(|i| &i.status);
    if node.iter != iter
        || crate::domain::attempt::current_attempt(events, node_id, iter) != key.attempt
    {
        return DialogFacts::Gone;
    }
    let under_way = || match declared_in_tentative(events, node_id, iter) {
        true => DialogFacts::Answered,
        false => DialogFacts::Running,
    };
    match status {
        Some(NodeStatus::Running) => under_way(),
        Some(NodeStatus::AwaitingUser) if waits_since_before_its_start(events, node_id, iter) => {
            under_way()
        }
        Some(NodeStatus::AwaitingUser) => match &node.awaiting {
            Some(a) if a.cause == AWAITING_CAUSE_HARNESS_DIALOG => {
                let id = a.dialog.as_ref().map_or("", |d| d.id.as_str());
                DialogFacts::AwaitingDialog(pdo_harness::probes::dialog_moment(harness, id))
            }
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

    /// The question `claude` asks while it works (CORE-553).
    fn permission() -> &'static HarnessDialog {
        CLAUDE_DIALOGS
            .iter()
            .find(|d| d.id == "permission_request")
            .unwrap()
    }

    fn sight(shown: Option<&'static HarnessDialog>, twice: bool, starting: bool) -> Sight {
        Sight {
            shown,
            twice,
            starting,
        }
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
        let key = AttemptKey::new("r", "n", 1, attempt);
        dialog_facts(events, &project(events).unwrap(), &key, "claude")
    }

    fn declared_on(dialog: &HarnessDialog) -> Event {
        event(EventKind::NodeAwaitingUser, Some(awaiting_payload(dialog)))
    }

    fn declared() -> Event {
        declared_on(dialog())
    }

    #[test]
    fn a_running_node_showing_the_dialog_declares_the_wait() {
        let events = log(vec![]);
        assert_eq!(facts(&events, 1), DialogFacts::Running);
        assert_eq!(
            next_step(&DialogFacts::Running, sight(Some(dialog()), false, true)),
            DialogStep::Declare(dialog())
        );
    }

    #[test]
    fn a_node_without_a_dialog_is_left_alone_and_watched_as_long_as_it_runs() {
        for starting in [true, false] {
            for facts in [DialogFacts::Running, DialogFacts::Answered] {
                let nothing = sight(None, false, starting);
                assert_eq!(next_step(&facts, nothing), DialogStep::Keep);
                assert!(!nothing.worth_the_log());
            }
        }
    }

    #[test]
    fn a_dialog_of_the_start_is_not_declared_once_the_node_works() {
        // Its words may be quoted by then.
        for twice in [false, true] {
            let late = sight(Some(dialog()), twice, false);
            assert_eq!(next_step(&DialogFacts::Running, late), DialogStep::Keep);
            assert!(!late.worth_the_log());
        }
    }

    #[test]
    fn the_wait_lifts_once_the_dialog_left_the_screen() {
        let events = log(vec![declared()]);
        let awaiting = DialogFacts::AwaitingDialog(DialogMoment::Start);
        assert_eq!(facts(&events, 1), awaiting);
        assert_eq!(
            next_step(&awaiting, sight(Some(dialog()), true, false)),
            DialogStep::Keep
        );
        assert_eq!(
            next_step(&awaiting, sight(None, false, false)),
            DialogStep::Lift
        );
    }

    #[test]
    fn a_question_seen_twice_in_a_row_declares_the_wait_at_any_time() {
        for starting in [true, false] {
            let once = sight(Some(permission()), false, starting);
            assert_eq!(next_step(&DialogFacts::Running, once), DialogStep::Keep);
            assert!(!once.worth_the_log(), "seen once, the log is not read");
            let twice = sight(Some(permission()), true, starting);
            assert!(twice.worth_the_log());
            assert_eq!(
                next_step(&DialogFacts::Running, twice),
                DialogStep::Declare(permission())
            );
        }
    }

    #[test]
    fn a_second_question_of_the_tentative_declares_a_second_wait() {
        let answered = event(
            EventKind::NodeResumed,
            Some(serde_json::json!({ "source": SOURCE_DIALOG_ANSWERED })),
        );
        let events = log(vec![declared_on(permission()), answered]);
        assert_eq!(facts(&events, 1), DialogFacts::Answered);
        assert_eq!(
            next_step(
                &DialogFacts::Answered,
                sight(Some(permission()), true, false)
            ),
            DialogStep::Declare(permission())
        );
    }

    #[test]
    fn the_wait_on_a_question_lifts_once_it_left_the_screen() {
        // Gone, or its countdown is back (then no dialog is read).
        let events = log(vec![declared_on(permission())]);
        let awaiting = DialogFacts::AwaitingDialog(DialogMoment::AnyTime);
        assert_eq!(facts(&events, 1), awaiting);
        assert_eq!(
            next_step(&awaiting, sight(Some(permission()), true, false)),
            DialogStep::Keep
        );
        assert_eq!(
            next_step(&awaiting, sight(None, false, false)),
            DialogStep::Lift
        );
        // The words of a dialog of the start, quoted, do not hold its wait.
        assert_eq!(
            next_step(&awaiting, sight(Some(dialog()), true, false)),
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
            next_step(&DialogFacts::Answered, sight(Some(dialog()), true, true)),
            DialogStep::Keep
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
        for shown in [None, Some(dialog()), Some(permission())] {
            for starting in [true, false] {
                assert_eq!(
                    next_step(&DialogFacts::AwaitingOther, sight(shown, true, starting)),
                    DialogStep::Keep
                );
            }
        }
    }

    #[test]
    fn a_wait_declared_again_gives_way_to_the_dialog_once() {
        let asked = || {
            let question = serde_json::json!({ "cause": "declared", "message": "Colour?" });
            event(EventKind::NodeAwaitingUser, Some(question))
        };
        let died = event(EventKind::NodeInterrupted, None);
        // Its session died while it waited, then a person had it resumed.
        let mut again = asked();
        again.payload.as_mut().unwrap()["actor"] = serde_json::json!({ "kind": "local_operator" });
        let mut events = log(vec![asked(), died, started(1), again]);
        assert_eq!(facts(&events, 1), DialogFacts::Running);
        events.push(declared());
        let awaiting = DialogFacts::AwaitingDialog(DialogMoment::Start);
        assert_eq!(facts(&events, 1), awaiting);
        // Answered: the wait is back, over a dialog still printed.
        events.extend([resumed_at("2026-12-01T00:00:25Z"), asked()]);
        assert_eq!(facts(&events, 1), DialogFacts::Answered);
        assert_eq!(
            next_step(&DialogFacts::Answered, sight(Some(dialog()), true, true)),
            DialogStep::Keep
        );
        // The harness exited on that answer all the same.
        let end = at_secs("2026-12-01T00:00:30Z");
        assert!(exited_on_dialog(&events, "n", 1, end).is_some());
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
    fn a_session_dying_on_a_question_asked_at_work_did_not_exit_on_it() {
        // CORE-553: no answer to it exits Claude Code.
        let end = at_secs("2026-12-01T00:00:30Z");
        let waiting = log(vec![declared_on(permission())]);
        assert_eq!(exited_on_dialog(&waiting, "n", 1, end), None);
        let lifted = log(vec![
            declared_on(permission()),
            resumed_at("2026-12-01T00:00:25Z"),
        ]);
        assert_eq!(exited_on_dialog(&lifted, "n", 1, end), None);
        // A log older than `exits` is of a dialog that may exit it.
        let mut old = declared();
        let payload = old.payload.as_mut().unwrap();
        let dialog = payload["dialog"].as_object_mut().unwrap();
        assert_eq!(dialog.remove("exits"), Some(serde_json::json!(true)));
        assert!(exited_on_dialog(&log(vec![old]), "n", 1, end).is_some());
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
        assert_eq!(
            next_step(&DialogFacts::Gone, sight(Some(permission()), true, false)),
            DialogStep::Done
        );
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
