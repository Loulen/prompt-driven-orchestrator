//! The **Attente déclarée** rule (#810, ADR-0069), in one place: Stats ›
//! Performance subtracts it from the wall-clock, and the Run projection exposes
//! it per iteration ([`crate::domain::state::IterationInfo::waited_ms`] and
//! `open_wait_since`), so the node panel and the report always agree. The
//! lifecycle telemetry reads the same causes ([`opens_declared_wait`]).

use std::collections::HashMap;

use serde_json::{json, Value};

use crate::domain::event::{Event, EventKind};
use crate::domain::state::{
    AwaitingInfo, AWAITING_CAUSE_COMPLETION_NOT_RELEASED, AWAITING_CAUSE_DECLARED,
    AWAITING_CAUSE_HARNESS_DIALOG, AWAITING_CAUSE_SECRET_REQUESTED, AWAITING_CAUSE_TURN_ENDED,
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
    let marker = events.iter().rev().find(|e| {
        e.kind == EventKind::NodeAwaitingUser
            && e.node_id.as_deref() == Some(node_id)
            && e.iter.is_none_or(|i| i == iter)
    })?;
    Some(awaiting_cause(marker.payload.as_ref()).unwrap_or(AWAITING_CAUSE_DECLARED))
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
        // Which item of a collection asks is read off the items.
        item: _,
        others_waiting: _,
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
#[derive(Debug, Default)]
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
