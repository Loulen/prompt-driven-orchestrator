//! The end a node asks for its Run: `pdo fail` under `auto_fail`, or `pdo skip`.
//!
//! The node's event says it ends the Run, and the Run's end is written after it:
//! at once, or on the resume if the Run is paused (a paused Run does not end,
//! CORE-678). Until then the log is where this end is read.

use serde_json::Value;

use crate::domain::event::{Event, EventKind};

/// The key, on the payload of a `NodeFailed` or a `NodeCompleted`, of a node
/// that ends its Run.
const ENDS_RUN: &str = "ends_run";

/// The end a node asked for its Run, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AskedEnd {
    Failed { reason: String },
    Skipped { reason: String },
}

impl AskedEnd {
    fn reason(&self) -> &str {
        match self {
            AskedEnd::Failed { reason } | AskedEnd::Skipped { reason } => reason,
        }
    }

    /// The event that ends the Run.
    pub fn event_kind(&self) -> EventKind {
        match self {
            AskedEnd::Failed { .. } => EventKind::RunFailed,
            AskedEnd::Skipped { .. } => EventKind::RunSkipped,
        }
    }

    /// The payload of that event.
    pub fn payload(&self) -> Value {
        serde_json::json!({ "reason": self.reason() })
    }
}

impl std::fmt::Display for AskedEnd {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let status = match self {
            AskedEnd::Failed { .. } => "failed",
            AskedEnd::Skipped { .. } => "skipped",
        };
        write!(f, "run {status}: {}", self.reason())
    }
}

/// Mark the payload of a node's event: this node ends its Run.
pub fn ending_the_run(mut node_payload: Value) -> Value {
    node_payload[ENDS_RUN] = Value::Bool(true);
    node_payload
}

/// The end a node asked for and the log does not hold yet, the oldest if there
/// are several. A Run re-opened since, or a node settled, launched again or
/// reset since, no longer asks for it.
pub fn asked_end(events: &[Event]) -> Option<AskedEnd> {
    let mut asked: Vec<(&Event, AskedEnd)> = Vec::new();
    for event in events {
        match event.kind {
            EventKind::RunCompleted
            | EventKind::RunFailed
            | EventKind::RunSkipped
            | EventKind::RunHalted => asked.clear(),
            EventKind::CommandIssued if reopens(event) => asked.clear(),
            EventKind::NodeInvalidated => asked.retain(|(by, _)| by.node_id != event.node_id),
            EventKind::NodeWaiting
            | EventKind::NodeStarted
            | EventKind::NodeCompleted
            | EventKind::NodeAutoCompleted
            | EventKind::NodeFailed => {
                asked.retain(|(by, _)| (&by.node_id, by.iter) != (&event.node_id, event.iter));
                asked.extend(asked_by(event).map(|end| (event, end)));
            }
            _ => {}
        }
    }
    asked.into_iter().next().map(|(_, end)| end)
}

fn asked_by(event: &Event) -> Option<AskedEnd> {
    let payload = event.payload.as_ref()?;
    if payload.get(ENDS_RUN) != Some(&Value::Bool(true)) {
        return None;
    }
    let reason = payload["reason"].as_str().unwrap_or_default().to_string();
    match event.kind {
        EventKind::NodeFailed => Some(AskedEnd::Failed { reason }),
        EventKind::NodeCompleted => Some(AskedEnd::Skipped { reason }),
        _ => None,
    }
}

fn reopens(event: &Event) -> bool {
    let command = event.payload.as_ref().and_then(|p| p["command"].as_str());
    matches!(command, Some("reopen_run" | "resume_run"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ev(kind: EventKind, node: Option<(&str, i64)>, payload: Value) -> Event {
        Event {
            id: None,
            run_id: "run-1".into(),
            ts: "2026-12-25T00:00:00Z".into(),
            kind,
            node_id: node.map(|(id, _)| id.to_string()),
            iter: node.map(|(_, iter)| iter),
            payload: Some(payload),
        }
    }

    fn fails(node: (&str, i64), reason: &str) -> Event {
        let payload = ending_the_run(json!({ "reason": reason }));
        ev(EventKind::NodeFailed, Some(node), payload)
    }

    fn skips(node: (&str, i64), reason: &str) -> Event {
        let payload = ending_the_run(json!({ "reason": reason, "skipped": true }));
        ev(EventKind::NodeCompleted, Some(node), payload)
    }

    fn failed(reason: &str) -> Option<AskedEnd> {
        let reason = reason.to_string();
        Some(AskedEnd::Failed { reason })
    }

    #[test]
    fn the_node_that_ends_its_run_says_how() {
        assert_eq!(asked_end(&[fails(("b", 1), "broken")]), failed("broken"));
        let skipped = asked_end(&[skips(("b", 1), "nothing to do")]).unwrap();
        assert_eq!(skipped.event_kind(), EventKind::RunSkipped);
        assert_eq!(skipped.payload(), json!({ "reason": "nothing to do" }));
        assert_eq!(skipped.to_string(), "run skipped: nothing to do");
    }

    #[test]
    fn a_failure_or_a_local_skip_that_does_not_end_the_run_asks_nothing() {
        let failure = json!({ "reason": "killed" });
        let skip = json!({ "skipped": true, "source": "skip_node" });
        for event in [
            ev(EventKind::NodeFailed, Some(("b", 1)), failure),
            ev(EventKind::NodeCompleted, Some(("b", 1)), skip),
        ] {
            assert_eq!(asked_end(&[event]), None);
        }
    }

    #[test]
    fn the_first_of_two_nodes_wins() {
        let log = [fails(("b", 1), "first"), skips(("c", 1), "second")];
        assert_eq!(asked_end(&log), failed("first"));
    }

    #[test]
    fn an_end_or_a_reopen_since_leaves_nothing_to_write() {
        let reopen = |command| json!({ "command": command });
        for since in [
            ev(EventKind::RunCompleted, None, json!({})),
            ev(EventKind::RunFailed, None, json!({})),
            ev(EventKind::RunSkipped, None, json!({})),
            ev(EventKind::RunHalted, None, json!({})),
            ev(EventKind::CommandIssued, None, reopen("reopen_run")),
            ev(EventKind::CommandIssued, None, reopen("resume_run")),
        ] {
            let kind = since.kind.clone();
            assert_eq!(asked_end(&[fails(("b", 1), "x"), since]), None, "{kind:?}");
        }
    }

    #[test]
    fn a_node_taken_up_since_no_longer_asks() {
        for since in [
            ev(EventKind::NodeStarted, Some(("b", 1)), json!({})),
            ev(EventKind::NodeWaiting, Some(("b", 1)), json!({})),
            ev(EventKind::NodeCompleted, Some(("b", 1)), json!({})),
            ev(EventKind::NodeInvalidated, Some(("b", 2)), json!({})),
        ] {
            let kind = since.kind.clone();
            assert_eq!(asked_end(&[fails(("b", 1), "x"), since]), None, "{kind:?}");
        }
    }

    /// The pause, the resume, another command, and the other laps and nodes.
    #[test]
    fn what_happens_beside_it_does_not_drop_it() {
        for since in [
            ev(EventKind::RunPaused, None, json!({})),
            ev(EventKind::RunResumed, None, json!({})),
            ev(EventKind::RunInterrupted, None, json!({ "reason": "c" })),
            ev(
                EventKind::CommandIssued,
                None,
                json!({ "command": "rename" }),
            ),
            ev(EventKind::NodeCompleted, Some(("b", 2)), json!({})),
            ev(EventKind::NodeCompleted, Some(("c", 1)), json!({})),
            ev(EventKind::NodeInvalidated, Some(("c", 1)), json!({})),
        ] {
            let kind = since.kind.clone();
            let log = [fails(("b", 1), "x"), since];
            assert_eq!(asked_end(&log), failed("x"), "{kind:?}");
        }
    }
}
