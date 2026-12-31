//! The **Attente déclarée** rule (#810, ADR-0069), in one place: Stats ›
//! Performance subtracts it from the wall-clock, and the Run projection exposes
//! it per iteration ([`crate::domain::state::IterationInfo::waited_ms`] and
//! `open_wait_since`), so the node panel and the report always agree. The
//! lifecycle telemetry reads the same causes ([`opens_declared_wait`]).

use std::collections::HashMap;

use serde_json::{json, Value};

use crate::domain::event::{Event, EventKind};
use crate::domain::last_session::last_session;
use crate::domain::projection::project;
use crate::domain::refused_work::RefusedWork;
use crate::domain::state::{
    AwaitingDialog, AwaitingInfo, NodeStatus, AWAITING_CAUSE_COMPLETION_NOT_RELEASED,
    AWAITING_CAUSE_DECLARED, AWAITING_CAUSE_HARNESS_DIALOG, AWAITING_CAUSE_SECRET_REQUESTED,
    AWAITING_CAUSE_TURN_ENDED,
};

/// The cause a `NodeAwaitingUser` carries. `declared_wait` writes `cause`; the
/// orchestrator binding's marker writes `reason` (ADR-0064) — read both keys.
/// `None` = an event with no cause at all: **ignored**, never a wait. Only a
/// pre-#810 spawn event could be in that shape (the primitive no longer writes
/// one), and counting it as a wait would subtract time nobody waited.
pub fn awaiting_cause(payload: Option<&Value>) -> Option<&str> {
    payload
        .and_then(|p| p.get("cause").or_else(|| p.get("reason")))
        .and_then(|v| v.as_str())
}

/// The cause of the wait lap `(node_id, iter)` is on when it reads
/// `AwaitingUser`: its last marker's. The node's own `awaiting` is of
/// whichever lap waited last.
pub fn lap_awaiting_cause<'a>(events: &'a [Event], node_id: &str, iter: i64) -> Option<&'a str> {
    let marker = &events[lap_marker(events, node_id, iter)?];
    Some(awaiting_cause(marker.payload.as_ref()).unwrap_or(AWAITING_CAUSE_DECLARED))
}

/// Where the last `NodeAwaitingUser` of lap `(node_id, iter)` is in `events`.
fn lap_marker(events: &[Event], node_id: &str, iter: i64) -> Option<usize> {
    events.iter().rposition(|e| {
        e.kind == EventKind::NodeAwaitingUser
            && e.node_id.as_deref() == Some(node_id)
            && e.iter.is_none_or(|i| i == iter)
    })
}

/// The wait the `NodeAwaitingUser` `event` declares.
pub fn wait_of(event: &Event) -> AwaitingInfo {
    // #588: the declared wait's cause and message. A legacy payload-less event
    // (pre-#588 spawn wait) reads as `declared` without a message; the binding
    // marker (ADR-0064) keeps its `reason` slug as the cause.
    let payload = event.payload.as_ref();
    let field = |key: &str| payload.and_then(|p| p.get(key));
    let text = |key: &str| field(key).and_then(|v| v.as_str());
    // CORE-367: the answers the wait proposes, gone with the wait.
    let options: Vec<String> = field("options")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|o| o.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    AwaitingInfo {
        cause: awaiting_cause(payload)
            .unwrap_or(AWAITING_CAUSE_DECLARED)
            .to_string(),
        message: text("message")
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string),
        since: event.ts.clone(),
        child_run_id: None,
        // CORE-400: a harness's dialog carries its words.
        dialog: field("dialog")
            .and_then(|d| serde_json::from_value::<AwaitingDialog>(d.clone()).ok()),
        multi: !options.is_empty() && field("multi").and_then(|v| v.as_bool()).unwrap_or(false),
        options,
        secret: text("secret").map(str::to_string),
    }
}

/// The wait of lap `(node_id, iter)` before its last start: what a resume of
/// its session declares again. `None` when it waited for nobody then, a first
/// start included.
pub fn wait_before_its_start(events: &[Event], node_id: &str, iter: i64) -> Option<AwaitingInfo> {
    let start = events.iter().rposition(|e| {
        e.kind == EventKind::NodeStarted
            && e.node_id.as_deref() == Some(node_id)
            && e.iter.unwrap_or(1) == iter
    })?;
    wait_to_restore(&events[..start], node_id, iter)
}

/// Whether the `NodeAwaitingUser` `event` declares `wait` again: all it asks,
/// not its date nor who had the session resumed (the `actor` of its payload).
pub fn declares(event: &Event, wait: &AwaitingInfo) -> bool {
    declared_again(&wait_of(event)) == declared_again(wait)
}

/// Whether lap `(node_id, iter)`, which waits, does so since before its last
/// start: a resume of its session declared its wait again.
pub fn waits_since_before_its_start(events: &[Event], node_id: &str, iter: i64) -> bool {
    let restored = wait_before_its_start(events, node_id, iter);
    let last = lap_marker(events, node_id, iter);
    restored
        .zip(last)
        .is_some_and(|(wait, at)| declares(&events[at], &wait))
}

/// The wait for a person that lap `(node_id, iter)` was on when its session
/// died or was set aside, or is on now when it is not interrupted: what a
/// resume of its session declares again (CORE-563). Its own, read off its last
/// marker: the node's `awaiting` is of whichever lap waited last. `None` when
/// it was at work, an orchestrator waiting for its children included. A
/// harness's dialog died with its session, and is declared again if it comes
/// back: the wait is the one it covered ([`wait_under_dialog`]). Nor when PDO
/// refused the work it had completed: it waited for nobody any more (CORE-763).
pub fn wait_to_restore(events: &[Event], node_id: &str, iter: i64) -> Option<AwaitingInfo> {
    let status = |events: &[Event]| {
        let run = project(events)?;
        run.nodes.get(node_id)?.lap_status(iter).cloned()
    };
    let mut lived = events;
    let mut was = status(lived)?;
    if was == NodeStatus::Interrupted {
        if RefusedWork::of(events, node_id, iter).is_some() {
            return None;
        }
        let end = last_session(events, node_id, iter)?.ended?;
        lived = &events[..end];
        was = status(lived)?;
    }
    if was != NodeStatus::AwaitingUser {
        return None;
    }
    let wait = wait_of(&lived[lap_marker(lived, node_id, iter)?]);
    if wait.cause == AWAITING_CAUSE_HARNESS_DIALOG {
        return wait_under_dialog(lived, node_id, iter);
    }
    opens_declared_wait(&wait.cause).then_some(wait)
}

/// The wait for a person that the last dialog of lap `(node_id, iter)` covered,
/// when the last thing it waited for is a dialog: a resumed harness may ask one
/// at its start, over the wait declared again. `None` when it covered none.
pub fn wait_under_dialog(events: &[Event], node_id: &str, iter: i64) -> Option<AwaitingInfo> {
    let at = lap_marker(events, node_id, iter)?;
    let cause = awaiting_cause(events[at].payload.as_ref());
    if cause != Some(AWAITING_CAUSE_HARNESS_DIALOG) {
        return None;
    }
    wait_to_restore(&events[..at], node_id, iter)
}

/// Does this cause open a declared wait? `children_pending` does not: an
/// orchestrator parked on `pdo run wait` is working, not waiting on a human
/// (CONTEXT.md § Durée active). Nor does `child_awaiting`, which is derived at
/// read and never written to the log. A turn end (`turn_ended`, CORE-364) does:
/// the agent gave the hand back to its human. A harness's dialog does
/// (CORE-400): the node waits on a person's answer; the request of a secret too.
pub fn opens_declared_wait(cause: &str) -> bool {
    cause == AWAITING_CAUSE_DECLARED
        || cause == AWAITING_CAUSE_TURN_ENDED
        || cause == AWAITING_CAUSE_COMPLETION_NOT_RELEASED
        || cause == AWAITING_CAUSE_HARNESS_DIALOG
        || cause == AWAITING_CAUSE_SECRET_REQUESTED
}

pub use pdo_session::domain::declared_wait::SOURCE_AGENT_RESUMED;

/// The `NodeAwaitingUser` payload that declares `wait` again as it was: every
/// field its declaration carried (its question, the answers it proposes, the
/// dialog, the secret). Its date is the new event's, and a child run's wait
/// is derived at read, never written.
pub fn declared_again(wait: &AwaitingInfo) -> Value {
    let AwaitingInfo {
        cause,
        message,
        since: _,
        child_run_id: _,
        options,
        multi,
        dialog,
        secret,
    } = wait;
    let mut payload = json!({ "cause": cause });
    if let Some(message) = message {
        payload["message"] = json!(message);
    }
    if !options.is_empty() {
        payload["options"] = json!(options);
    }
    if *multi {
        payload["multi"] = json!(true);
    }
    if let Some(dialog) = dialog {
        payload["dialog"] = json!(dialog);
    }
    if let Some(secret) = secret {
        payload["secret"] = json!(secret);
    }
    payload
}

fn wait_millis(opened_at: &str, closed_at: &str) -> Option<f64> {
    let start = chrono::DateTime::parse_from_rfc3339(opened_at).ok()?;
    let end = chrono::DateTime::parse_from_rfc3339(closed_at).ok()?;
    Some((end - start).num_milliseconds() as f64)
}

/// Fed the events of one Run in order, accumulates per execution
/// `(node_id, iter)` the **closed** declared waits, in milliseconds:
/// - an interval opens on a `NodeAwaitingUser` of cause `declared`,
///   `turn_ended` or `completion_not_released` (`children_pending` excluded);
/// - it closes on the FIRST `NodeResumed`, `NodeCompletionReleased` or terminal
///   event of the same key. A repeated `NodeAwaitingUser` with no lift in
///   between does not reopen it (a refreshed question is the same wait);
/// - an interval still open contributes nothing: that execution has not
///   finished waiting ([`Self::open_since`] says since when; the node panel
///   adds the open wait itself);
/// - a `NodeStarted` on a key **resets** it: a stopped-then-restarted attempt
///   runs at the same `(node, iter)`, and the wait of the attempt that was
///   thrown away is not the wait of the one that succeeded. A session back
///   with its Runner ([`Event::is_session_back`]) is the same attempt going
///   on: it resets nothing.
#[derive(Debug, Default, Clone)]
pub struct DeclaredWaitLedger {
    open: HashMap<(String, i64), String>,
    waited: HashMap<(String, i64), f64>,
}

impl DeclaredWaitLedger {
    pub fn observe(&mut self, event: &Event) {
        let Some(node_id) = event.node_id.clone() else {
            return;
        };
        let key = (node_id, event.iter.unwrap_or(1));
        match event.kind {
            EventKind::NodeStarted if event.is_session_back() => {}
            EventKind::NodeStarted => {
                self.open.remove(&key);
                self.waited.remove(&key);
            }
            EventKind::NodeAwaitingUser => {
                let Some(cause) = awaiting_cause(event.payload.as_ref()) else {
                    return;
                };
                if !opens_declared_wait(cause) {
                    return;
                }
                self.open.entry(key).or_insert_with(|| event.ts.clone());
            }
            EventKind::NodeResumed
            | EventKind::NodeCompletionReleased
            | EventKind::NodeCompleted
            | EventKind::NodeAutoCompleted
            | EventKind::NodeFailed
            | EventKind::NodeStopped
            | EventKind::NodeInterrupted
            | EventKind::NodeStale => self.close(key, &event.ts),
            _ => {}
        }
    }

    /// The archive of the Run, at `at`, ends every wait still open. Not a rule
    /// of [`declared_waits`]: a Run that ended long before its archive did not
    /// wait until then.
    pub fn close_all(&mut self, at: &str) {
        for key in self.open.keys().cloned().collect::<Vec<_>>() {
            self.close(key, at);
        }
    }

    /// The wait open on `key`, if any, ends at `at`.
    fn close(&mut self, key: (String, i64), at: &str) {
        let Some(opened_at) = self.open.remove(&key) else {
            return;
        };
        if let Some(millis) = wait_millis(&opened_at, at) {
            *self.waited.entry(key).or_insert(0.0) += millis.max(0.0);
        }
    }

    /// The closed declared wait of one execution, in milliseconds (`0` when none).
    pub fn waited_ms(&self, node_id: &str, iter: i64) -> f64 {
        self.waited
            .get(&(node_id.to_string(), iter))
            .copied()
            .unwrap_or(0.0)
    }

    /// When the declared wait still open on one execution began — the FIRST
    /// marker of that wait — or `None`.
    pub fn open_since(&self, node_id: &str, iter: i64) -> Option<&str> {
        self.open
            .get(&(node_id.to_string(), iter))
            .map(String::as_str)
    }

    pub fn into_waits(self) -> HashMap<(String, i64), f64> {
        self.waited
    }
}

/// The closed declared wait of every execution `(node_id, iter)` of one Run, in
/// milliseconds — see [`DeclaredWaitLedger`] for the rule.
pub fn declared_waits(events: &[Event]) -> HashMap<(String, i64), f64> {
    let mut ledger = DeclaredWaitLedger::default();
    for event in events {
        ledger.observe(event);
    }
    ledger.into_waits()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::projection::project;
    use pdo_session::domain::secret_request::request_payload;
    use pretty_assertions::assert_eq;

    const MIN: f64 = 60_000.0;

    fn at(clock: &str, kind: EventKind, payload: Value) -> Event {
        Event {
            id: None,
            run_id: "r".into(),
            ts: format!("2033-03-10T{clock}:00.000Z"),
            kind,
            node_id: Some("w".into()),
            iter: Some(1),
            payload: Some(payload),
        }
    }

    fn event(kind: EventKind, payload: Value) -> Event {
        Event {
            id: None,
            run_id: "r".into(),
            ts: "2026-01-01T00:00:00Z".into(),
            node_id: (kind != EventKind::RunStarted).then(|| "a".into()),
            kind,
            iter: Some(1),
            payload: Some(payload),
        }
    }

    #[test]
    fn a_wait_declared_again_keeps_all_it_carried() {
        let dialog = json!({ "id": "trust", "title": "t", "hint": "h", "summary": "s" });
        for declared in [
            json!({ "cause": "turn_ended" }),
            json!({ "cause": "declared", "message": "which one?" }),
            json!({ "cause": "declared", "message": "which ones?",
                    "options": ["blue", "green"], "multi": true }),
            json!({ "cause": "harness_dialog", "message": "trust it?", "dialog": dialog }),
            request_payload("DEMO"),
        ] {
            let run = project(&[
                event(EventKind::RunStarted, json!({ "pipeline_name": "p" })),
                event(EventKind::NodeStarted, json!({})),
                event(EventKind::NodeAwaitingUser, declared.clone()),
            ])
            .unwrap();
            let wait = run.nodes["a"].awaiting.as_ref().unwrap();
            assert_eq!(declared_again(wait), declared);
        }
    }

    fn of_lap(iter: i64, kind: EventKind, payload: Value) -> Event {
        Event {
            iter: Some(iter),
            ..event(kind, payload)
        }
    }

    /// What `a` waited for, once `after` followed its first start.
    fn restored(after: Vec<Event>) -> Option<AwaitingInfo> {
        let mut events = vec![
            event(EventKind::RunStarted, json!({ "pipeline_name": "p" })),
            event(EventKind::NodeStarted, json!({})),
        ];
        events.extend(after);
        wait_to_restore(&events, "a", 1)
    }

    fn asks() -> Value {
        json!({ "cause": "declared", "message": "which ones?",
                "options": ["blue", "green"], "multi": true })
    }

    fn died() -> Event {
        event(
            EventKind::NodeInterrupted,
            json!({ "reason": "session_died: gone" }),
        )
    }

    #[test]
    fn a_node_that_waited_when_its_session_died_waits_again_for_the_same() {
        for asked in [
            asks(),
            json!({ "cause": "turn_ended" }),
            json!({ "cause": "completion_not_released" }),
            request_payload("DEMO"),
        ] {
            let waits = event(EventKind::NodeAwaitingUser, asked.clone());
            let wait = restored(vec![waits, died()]).unwrap();
            assert_eq!(declared_again(&wait), asked);
        }
    }

    #[test]
    fn a_live_session_that_waits_waits_again_for_the_same() {
        let wait = restored(vec![event(EventKind::NodeAwaitingUser, asks())]).unwrap();
        assert_eq!(declared_again(&wait), asks());
    }

    #[test]
    fn a_wait_lifted_before_the_death_is_not_restored() {
        assert_eq!(restored(vec![died()]), None, "it never waited");
        for lifts in [EventKind::NodeResumed, EventKind::NodeCompletionReleased] {
            let waits = event(EventKind::NodeAwaitingUser, asks());
            let lifted = event(lifts, json!({}));
            assert_eq!(restored(vec![waits, lifted, died()]), None);
        }
    }

    #[test]
    fn a_wait_for_no_person_is_not_restored() {
        let dialog = json!({ "id": "trust", "title": "t", "hint": "h", "summary": "s" });
        for asked in [
            json!({ "reason": "children_pending" }),
            json!({ "cause": "harness_dialog", "message": "trust it?", "dialog": dialog }),
        ] {
            let waits = event(EventKind::NodeAwaitingUser, asked);
            assert_eq!(restored(vec![waits, died()]), None);
        }
    }

    #[test]
    fn a_wait_a_dialog_covered_is_the_one_restored() {
        let started = || event(EventKind::NodeStarted, json!({}));
        let question = || event(EventKind::NodeAwaitingUser, asks());
        let dialog = || {
            let payload = json!({ "cause": "harness_dialog", "message": "trust it?" });
            event(EventKind::NodeAwaitingUser, payload)
        };
        let resumed = || vec![question(), died(), started(), question(), dialog()];
        for then in [vec![], vec![died()]] {
            let log = [resumed(), then].concat();
            assert_eq!(declared_again(&restored(log).unwrap()), asks());
        }

        // Once the person typed their answer to it in the terminal.
        let typed = event(EventKind::NodeResumed, json!({ "source": "pty_enter" }));
        let first = event(EventKind::RunStarted, json!({ "pipeline_name": "p" }));
        let mut events = vec![first, started()];
        assert_eq!(wait_under_dialog(&events, "a", 1), None);
        events.extend(resumed());
        assert!(!waits_since_before_its_start(&events, "a", 1));
        events.push(typed);
        let under = wait_under_dialog(&events, "a", 1).unwrap();
        assert_eq!(declared_again(&under), asks());
        // A person had it resumed: the journal says who.
        let mut asked = asks();
        asked["actor"] = json!({ "kind": "local_operator" });
        events.push(event(EventKind::NodeAwaitingUser, asked));
        assert!(waits_since_before_its_start(&events, "a", 1));
        assert_eq!(wait_under_dialog(&events, "a", 1), None);
    }

    #[test]
    fn a_wait_the_agent_declares_is_not_one_from_before_its_start() {
        let started = |payload| event(EventKind::NodeStarted, payload);
        let mut events = vec![
            event(EventKind::RunStarted, json!({ "pipeline_name": "p" })),
            started(json!({})),
            event(EventKind::NodeAwaitingUser, asks()),
        ];
        assert!(!waits_since_before_its_start(&events, "a", 1), "launched");
        let other = json!({ "cause": "declared", "message": "and now?" });
        events.extend([
            died(),
            started(json!({})),
            event(EventKind::NodeAwaitingUser, other),
        ]);
        assert!(!waits_since_before_its_start(&events, "a", 1), "resumed");
    }

    #[test]
    fn each_item_of_a_collection_waits_again_for_its_own() {
        let mut opened = event(
            EventKind::CollectionStarted,
            json!({ "region_id": "c", "total_items": 3, "entry": "a" }),
        );
        (opened.node_id, opened.iter) = (None, None);
        let first = json!({ "cause": "declared", "message": "first?" });
        let third = json!({ "cause": "declared", "message": "third?" });
        let events = [
            event(EventKind::RunStarted, json!({ "pipeline_name": "p" })),
            opened,
            of_lap(1, EventKind::NodeStarted, json!({})),
            of_lap(2, EventKind::NodeStarted, json!({})),
            of_lap(3, EventKind::NodeStarted, json!({})),
            of_lap(1, EventKind::NodeAwaitingUser, first.clone()),
            of_lap(3, EventKind::NodeAwaitingUser, third.clone()),
            of_lap(1, EventKind::NodeInterrupted, json!({})),
            of_lap(2, EventKind::NodeInterrupted, json!({})),
        ];
        let restored = |iter| wait_to_restore(&events, "a", iter).map(|w| declared_again(&w));
        assert_eq!(restored(1), Some(first));
        assert_eq!(restored(2), None);
        assert_eq!(restored(3), Some(third), "alive, it still waits");
    }

    /// CORE-763: a « Reopen » whose harness is missing opened no session.
    #[test]
    fn a_reopening_given_up_leaves_the_wait_to_declare_again() {
        let given_up = || {
            let missing = json!({ "reason_code": "harness_binary_missing" });
            event(EventKind::NodeInterrupted, missing)
        };
        let started = || event(EventKind::NodeStarted, json!({}));
        let waits = event(EventKind::NodeAwaitingUser, asks());
        let wait = restored(vec![waits, died(), given_up(), started(), given_up()]);
        assert_eq!(wait.map(|wait| declared_again(&wait)), Some(asks()));
    }

    /// CORE-763: nor did a Reprise whose session could not start.
    #[test]
    fn a_reprise_given_up_leaves_the_wait_to_declare_again() {
        let mut aside = event(
            EventKind::RunSetAside,
            json!({ "runner": "r1", "nodes": [{ "node_id": "a", "iter": 1 }] }),
        );
        (aside.node_id, aside.iter) = (None, None);
        for code in ["harness_binary_missing", "resume_failed"] {
            let given_up = event(EventKind::NodeInterrupted, json!({ "reason_code": code }));
            for started in [None, Some(event(EventKind::NodeStarted, json!({})))] {
                let mut log = vec![event(EventKind::NodeAwaitingUser, asks()), aside.clone()];
                log.extend(started);
                log.push(given_up.clone());
                let wait = restored(log);
                assert_eq!(wait.map(|w| declared_again(&w)), Some(asks()), "{code}");
            }
        }
    }

    fn awaiting(clock: &str) -> Event {
        let payload = json!({ "cause": AWAITING_CAUSE_DECLARED });
        at(clock, EventKind::NodeAwaitingUser, payload)
    }

    fn ledger(events: &[Event]) -> DeclaredWaitLedger {
        let mut ledger = DeclaredWaitLedger::default();
        events.iter().for_each(|event| ledger.observe(event));
        ledger
    }

    #[test]
    fn a_session_back_with_its_runner_keeps_the_waits_it_closed() {
        let ledger = ledger(&[
            at("10:00", EventKind::NodeStarted, json!({ "attempt": 1 })),
            awaiting("10:10"),
            at("10:30", EventKind::NodeResumed, json!({})),
            at("11:00", EventKind::NodeInterrupted, json!({})),
            at(
                "11:05",
                EventKind::NodeStarted,
                json!({ "attempt": 1, "back": true }),
            ),
            awaiting("11:10"),
            at("11:12", EventKind::NodeResumed, json!({})),
        ]);
        assert_eq!(ledger.waited_ms("w", 1), 22.0 * MIN);
    }

    #[test]
    fn a_wait_open_when_the_runner_is_lost_counts_up_to_the_loss() {
        let ledger = ledger(&[
            at("10:00", EventKind::NodeStarted, json!({ "attempt": 1 })),
            awaiting("10:10"),
            at("10:20", EventKind::NodeInterrupted, json!({})),
            at(
                "10:25",
                EventKind::NodeStarted,
                json!({ "attempt": 1, "back": true }),
            ),
        ]);
        assert_eq!(ledger.waited_ms("w", 1), 10.0 * MIN);
        assert_eq!(ledger.open_since("w", 1), None);
    }
}
