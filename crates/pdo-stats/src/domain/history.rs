//! The history of the Runs as the extensions read it: what a Run of a
//! period says of itself (its Pipeline, absorptions applied, its version, its
//! state, its parent), a Run's events in the frozen shape of `/ws`, and the
//! agent attempts whose Messages de pilotage are read. Pure: the use case
//! reads the log and the transcripts.

use chrono::{DateTime, SecondsFormat, Utc};
use pdo_extension_api::{HistoricRun, RunEvent, RunPeriod};
use pdo_run::domain::event::{Event, EventKind};
use pdo_run::domain::projection::project;
use serde_json::Value;

use super::absorption::resolver::AbsorptionResolver;
use super::performance::node_defs::{node_defs_from_payload, NodeStartFields};

/// The bounds of `period` as the event log writes its instants (UTC,
/// milliseconds, `Z`: `2026-11-01T00:00:00.000Z`), the log comparing them as
/// text; or why it is no period of Runs: a bound that is no RFC 3339 instant,
/// or a `from` after its `to` (`from` = `to` is an empty period). A malformed
/// period is refused, never read as one without Runs.
pub fn period_bounds(period: &RunPeriod) -> Result<(String, String), String> {
    let instant = |bound: &str, raw: &str| {
        DateTime::parse_from_rfc3339(raw)
            .map(|at| at.with_timezone(&Utc))
            .map_err(|_| format!("the period's {bound} {raw:?} is not an RFC 3339 instant"))
    };
    let (from, to) = (instant("from", &period.from)?, instant("to", &period.to)?);
    if from > to {
        return Err(format!(
            "the period's from {:?} is after its to {:?}",
            period.from, period.to
        ));
    }
    let log = |at: DateTime<Utc>| at.to_rfc3339_opts(SecondsFormat::Millis, true);
    Ok((log(from), log(to)))
}

/// The Run `run_id`, started at `started_at` with the `run_started`
/// `payload`, as its `events` and the absorptions say it.
pub fn historic_run(
    run_id: &str,
    started_at: &str,
    payload: &Value,
    events: &[Event],
    resolver: &AbsorptionResolver,
) -> HistoricRun {
    let identity = resolver.run_identity(payload);
    let text = |key: &str| payload.get(key).and_then(Value::as_str).map(str::to_string);
    let (status, archived) = status_of(events);
    HistoricRun::new(
        run_id,
        started_at,
        identity.pipeline_key,
        identity.pipeline_name,
    )
    .launched_as(identity.raw_pipeline_key)
    .of_version(pipeline_version(payload))
    .in_status(status, archived)
    .child_of(text("parent_run_id"))
    .in_project(text("project_id"))
}

/// The version a `run_started` payload froze (ADR-0088): `{"number",
/// "title"}`, or a bare number.
fn pipeline_version(payload: &Value) -> Option<u32> {
    let version = payload.get("pipeline_version")?;
    version
        .get("number")
        .unwrap_or(version)
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
}

/// The state of a Run as `GET /runs/{id}` names it, **before** its archive,
/// and whether it was archived: an archived Run keeps the state it ended in.
fn status_of(events: &[Event]) -> (String, bool) {
    let archived = events.iter().any(|e| e.kind == EventKind::RunArchived);
    let before: Vec<Event> = events
        .iter()
        .filter(|e| e.kind != EventKind::RunArchived)
        .cloned()
        .collect();
    let status = project(&before)
        .and_then(|state| serde_json::to_value(state.status).ok())
        .and_then(|status| status.as_str().map(str::to_string))
        .unwrap_or_else(|| "running".to_string());
    (status, archived)
}

/// One event in the frozen shape of `/ws`.
pub fn run_event(event: &Event) -> Option<RunEvent> {
    serde_json::to_value(event)
        .ok()
        .and_then(|wire| serde_json::from_value(wire).ok())
}

/// The Projet a Run's events record at its launch, and whether they hold its
/// start at all: a log without `RunStarted` is no Run. An empty `project_id`
/// is no Projet, as the list of the readable Runs reads it.
pub fn started_project(events: &[Event]) -> Option<Option<String>> {
    let started = events.iter().find(|e| e.kind == EventKind::RunStarted)?;
    Some(
        started
            .started_project_id()
            .filter(|project| !project.is_empty())
            .map(str::to_string),
    )
}

/// The `run_started` payload of a Run's events (`Null` without one).
pub fn started_payload(events: &[Event]) -> Value {
    events
        .iter()
        .find(|e| e.kind == EventKind::RunStarted)
        .and_then(|e| e.payload.clone())
        .unwrap_or(Value::Null)
}

/// One attempt of an agent Node: a `NodeStarted` whose session is read for
/// its Messages de pilotage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentAttempt {
    pub node_id: String,
    pub iter: i64,
    pub harness: String,
    pub interactive: bool,
    /// Whether it worked in its own sub-worktree (else the Run's worktree).
    pub isolated: bool,
    pub session_id: Option<String>,
}

/// Every attempt of an agent Node of a Run, in start order: one per
/// `NodeStarted`, a script Node excluded, a re-attach that resumes the same
/// session (same NodeRun, harness and session id, or no session id twice)
/// counted once. Each reads the frozen fields of its
/// `NodeStarted`, the Run's snapshot standing in for an older one, as Stats
/// › Performance reads them.
pub fn agent_attempts(payload: &Value, events: &[Event]) -> Vec<AgentAttempt> {
    let defs = node_defs_from_payload(payload);
    let mut attempts: Vec<AgentAttempt> = Vec::new();
    for event in events.iter().filter(|e| e.kind == EventKind::NodeStarted) {
        let Some(node_id) = event.node_id.clone() else {
            continue;
        };
        let fields = NodeStartFields::read(event.payload.as_ref(), defs.get(&node_id));
        if fields.node_type == "script" {
            continue;
        }
        let attempt = AgentAttempt {
            iter: event.iter.unwrap_or(1),
            harness: fields.harness,
            interactive: fields.interactive,
            isolated: fields.isolated,
            session_id: fields.session_id,
            node_id,
        };
        // A re-attach resumes the session it pinned: one transcript, read once.
        // Two starts of a NodeRun without session id cannot be told apart:
        // one attempt, as Stats › Performance reads one per NodeRun.
        let resumed = attempts.iter_mut().find(|known| {
            (
                &known.node_id,
                known.iter,
                &known.harness,
                &known.session_id,
            ) == (
                &attempt.node_id,
                attempt.iter,
                &attempt.harness,
                &attempt.session_id,
            )
        });
        match resumed {
            Some(known) => *known = attempt,
            None => attempts.push(attempt),
        }
    }
    attempts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::absorption::AbsorptionRow;

    fn event(kind: EventKind, node: Option<&str>, payload: Value) -> Event {
        Event {
            id: None,
            run_id: "r1".into(),
            ts: "2026-11-30T10:00:00Z".into(),
            kind,
            node_id: node.map(str::to_string),
            iter: node.map(|_| 1),
            payload: Some(payload),
        }
    }

    fn started(payload: Value) -> Event {
        event(EventKind::RunStarted, None, payload)
    }

    fn absorbed(member: &str, absorbent: &str) -> AbsorptionResolver {
        AbsorptionResolver::from_rows(&[AbsorptionRow {
            dimension: "pipeline".into(),
            scope: String::new(),
            scope_name: String::new(),
            member: member.into(),
            member_name: member.into(),
            absorbent: absorbent.into(),
            absorbent_name: "Deploy".into(),
            origin: "rename".into(),
            created_at: String::new(),
        }])
    }

    #[test]
    fn a_run_counts_under_its_absorbent_with_its_version_and_parent() {
        let payload = serde_json::json!({
            "pipeline_id": "deploy-old", "pipeline_name": "Deploy (old)",
            "pipeline_version": { "number": 4, "title": "v4" },
            "parent_run_id": "r0", "project_id": "p1",
        });
        let events = [
            started(payload.clone()),
            event(EventKind::RunCompleted, None, Value::Null),
        ];
        let run = historic_run(
            "r1",
            "2026-11-30T10:00:00Z",
            &payload,
            &events,
            &absorbed("deploy-old", "deploy"),
        );
        assert_eq!(run.pipeline_id, "deploy");
        assert_eq!(run.launched_pipeline_id, "deploy-old");
        assert_eq!(run.pipeline_version, Some(4));
        assert_eq!(run.status, "completed");
        assert!(!run.archived);
        assert_eq!(run.parent_run_id.as_deref(), Some("r0"));
        assert_eq!(run.project_id.as_deref(), Some("p1"));

        let unabsorbed = historic_run("r1", "t", &payload, &events, &AbsorptionResolver::default());
        assert_eq!(unabsorbed.pipeline_id, "deploy-old");
        assert_eq!(unabsorbed.pipeline_name, "Deploy (old)");
    }

    #[test]
    fn an_archived_run_keeps_the_state_it_ended_in() {
        let payload = serde_json::json!({ "pipeline_name": "solo" });
        let events = [
            started(payload.clone()),
            event(EventKind::RunFailed, None, Value::Null),
            event(EventKind::RunArchived, None, Value::Null),
        ];
        let run = historic_run("r1", "t", &payload, &events, &Default::default());
        assert_eq!((run.status.as_str(), run.archived), ("failed", true));
        assert_eq!(run.pipeline_id, "solo", "no library id: its name");
        assert_eq!(run.pipeline_version, None);
        assert_eq!(run.parent_run_id, None);
    }

    #[test]
    fn an_event_keeps_its_wire_kind_and_its_actor() {
        let gesture = event(
            EventKind::NodeCompleted,
            Some("build"),
            serde_json::json!({ "source": "mark_node_done" }),
        )
        .with_actor(&pdo_kernel::Actor::LocalOperator);
        let wire = run_event(&gesture).unwrap();
        assert_eq!(wire.kind, "node_completed");
        assert_eq!(wire.node_id.as_deref(), Some("build"));
        assert_eq!(wire.actor(), Some(pdo_kernel::Actor::LocalOperator));
    }

    #[test]
    fn the_agent_attempts_skip_the_scripts_and_read_their_frozen_fields() {
        let payload = serde_json::json!({ "node_defs": [
            { "id": "build", "node_type": "script" },
            { "id": "write", "node_type": "agent", "isolated_worktree": true },
        ]});
        let events = [
            started(payload.clone()),
            event(EventKind::NodeStarted, Some("build"), serde_json::json!({})),
            event(
                EventKind::NodeStarted,
                Some("write"),
                serde_json::json!({ "harness": "copilot", "session_id": "s1" }),
            ),
            event(
                EventKind::NodeStarted,
                Some("chat"),
                serde_json::json!({ "node_type": "agent", "interactive": true,
                                    "isolated_worktree": false }),
            ),
        ];
        let attempts = agent_attempts(&payload, &events);
        assert_eq!(
            attempts,
            [
                AgentAttempt {
                    node_id: "write".into(),
                    iter: 1,
                    harness: "copilot".into(),
                    interactive: false,
                    isolated: true,
                    session_id: Some("s1".into()),
                },
                AgentAttempt {
                    node_id: "chat".into(),
                    iter: 1,
                    harness: "claude".into(),
                    interactive: true,
                    isolated: false,
                    session_id: None,
                },
            ]
        );
        assert_eq!(started_project(&events), Some(None));

        // A re-attach of `write` resumes `s1`: still one attempt. A restart on
        // a new session is a second one.
        let mut again = events.to_vec();
        again.push(event(
            EventKind::NodeStarted,
            Some("write"),
            serde_json::json!({ "harness": "copilot", "session_id": "s1" }),
        ));
        again.push(event(
            EventKind::NodeStarted,
            Some("write"),
            serde_json::json!({ "harness": "copilot", "session_id": "s2" }),
        ));
        let sessions: Vec<_> = agent_attempts(&payload, &again)
            .into_iter()
            .map(|a| (a.node_id, a.session_id))
            .collect();
        assert_eq!(
            sessions,
            [
                ("write".to_string(), Some("s1".to_string())),
                ("chat".to_string(), None),
                ("write".to_string(), Some("s2".to_string())),
            ]
        );
        assert_eq!(started_project(&events[1..]), None, "no start, no Run");
    }

    #[test]
    fn two_starts_of_a_noderun_without_session_id_are_one_attempt() {
        let payload = serde_json::json!({});
        let bare = || {
            event(
                EventKind::NodeStarted,
                Some("write"),
                serde_json::json!({ "node_type": "agent" }),
            )
        };
        let events = [started(payload.clone()), bare(), bare()];
        assert_eq!(agent_attempts(&payload, &events).len(), 1);
    }

    #[test]
    fn an_empty_project_is_no_project() {
        let events = [started(serde_json::json!({ "project_id": "" }))];
        assert_eq!(started_project(&events), Some(None));
        let events = [started(serde_json::json!({ "project_id": "p1" }))];
        assert_eq!(started_project(&events), Some(Some("p1".to_string())));
    }

    #[test]
    fn the_period_bounds_are_written_as_the_log_writes_its_instants() {
        let period = RunPeriod::new("2026-11-01T01:00:00+02:00", "2026-11-01T00:00:00Z");
        assert_eq!(
            period_bounds(&period),
            Ok((
                "2026-10-31T23:00:00.000Z".to_string(),
                "2026-11-01T00:00:00.000Z".to_string()
            ))
        );
        assert!(period_bounds(&RunPeriod::new("garbage", "x")).is_err());
    }
}
