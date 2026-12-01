//! The Verdict de passage (MT-19) as an extension reads it in a Run's events
//! ([`Host::run_events`](crate::Host::run_events), `on_event`): the
//! `scenario_verdict_recorded` the core appends at the completion of a Node
//! whose output declares the reserved frontmatter key `scenario_verdict`.

use serde::{Deserialize, Serialize};

use crate::RunEvent;

/// The wire name of the event: `kind` of the [`RunEvent`].
pub const SCENARIO_VERDICT_RECORDED: &str = "scenario_verdict_recorded";

/// `pass` or `fail`: `fail` when a step of a scenario failed or a finding was
/// blocking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PassageVerdict {
    Pass,
    Fail,
}

/// One Verdict de passage: the Passage of scenarios `(node_id, iter)`, the
/// output port that carried it, its verdict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ScenarioVerdict {
    pub node_id: String,
    pub iter: i64,
    pub port: String,
    pub verdict: PassageVerdict,
}

impl RunEvent {
    /// The Verdict de passage this event records: `None` for an event of
    /// another kind, or one whose payload does not read
    /// (`{"node", "iter", "port", "verdict"}`).
    pub fn scenario_verdict(&self) -> Option<ScenarioVerdict> {
        if self.kind != SCENARIO_VERDICT_RECORDED {
            return None;
        }
        let payload = self.payload.as_ref()?;
        Some(ScenarioVerdict {
            node_id: payload.get("node")?.as_str()?.to_string(),
            iter: payload.get("iter")?.as_i64()?,
            port: payload.get("port")?.as_str()?.to_string(),
            verdict: serde_json::from_value(payload.get("verdict")?.clone()).ok()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recorded(payload: serde_json::Value) -> RunEvent {
        RunEvent::new("r1", "2026-12-01T10:00:00Z", SCENARIO_VERDICT_RECORDED)
            .on_node("tester", 2)
            .with_payload(payload)
    }

    #[test]
    fn a_recorded_verdict_reads_its_passage_port_and_verdict() {
        let event = recorded(serde_json::json!({
            "node": "tester", "iter": 2, "port": "report", "verdict": "fail",
            "actor": { "kind": "local_operator" },
        }));
        assert_eq!(
            event.scenario_verdict(),
            Some(ScenarioVerdict {
                node_id: "tester".into(),
                iter: 2,
                port: "report".into(),
                verdict: PassageVerdict::Fail,
            })
        );
    }

    #[test]
    fn another_kind_or_an_unreadable_payload_is_no_verdict() {
        let other = RunEvent::new("r1", "t", "node_completed").with_payload(
            serde_json::json!({ "node": "tester", "iter": 1, "port": "report", "verdict": "pass" }),
        );
        assert_eq!(other.scenario_verdict(), None);
        let maybe = recorded(
            serde_json::json!({ "node": "tester", "iter": 1, "port": "report", "verdict": "maybe" }),
        );
        assert_eq!(maybe.scenario_verdict(), None);
        assert_eq!(
            RunEvent::new("r1", "t", SCENARIO_VERDICT_RECORDED).scenario_verdict(),
            None
        );
    }
}
