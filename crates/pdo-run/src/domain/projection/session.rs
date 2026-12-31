//! The commands of a Run de session: relaunched, configured.

use pdo_session::domain::names::HOSTED_NODE;

use crate::domain::event::Event;
use crate::domain::session_run::{command_of, configuration_of, CONFIGURE, RELAUNCH};
use crate::domain::state::*;

/// A relaunch starts the Run again whatever ended it, its agent not started
/// yet; a configuration is the agent of its next launch. Inert on any other
/// Run, and on one archived.
pub(super) fn apply_session_command(state: &mut RunState, event: &Event) {
    let Some((command, payload)) = command_of(event) else {
        return;
    };
    let Some(session) = state.session.as_mut() else {
        return;
    };
    match command {
        RELAUNCH if state.status != RunStatus::Archived => {
            session.starter = event.actor();
            state.status = RunStatus::Running;
            state.completed_at = None;
            state.failure_reason = None;
            state.awaiting_reason = None;
            state.awaiting_reason_code = None;
            state.affectation.preparation = None;
            state.affectation.preparation_failure = None;
            state.nodes.remove(HOSTED_NODE);
        }
        CONFIGURE => {
            if let Some(config) = configuration_of(payload) {
                session.open.config = config;
                state.agent_choice = payload
                    .get("choice")
                    .and_then(|v| serde_json::from_value(v.clone()).ok());
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::event::EventKind;
    use crate::domain::projection::project;
    use crate::domain::session_run::{SessionRun, SESSION};
    use pdo_extension_api::{HostedConfig, OpenSession};
    use pdo_kernel::Actor;
    use serde_json::json;

    fn event(kind: EventKind, node: Option<&str>, payload: serde_json::Value) -> Event {
        Event {
            id: None,
            run_id: "r".into(),
            ts: "2026-12-31T10:00:00Z".into(),
            kind,
            node_id: node.map(str::to_string),
            iter: node.map(|_| 1),
            payload: Some(payload),
        }
    }

    fn halted() -> Vec<Event> {
        let session = SessionRun::new("test", &OpenSession::agent("k"), None);
        vec![
            event(
                EventKind::RunStarted,
                None,
                json!({ "pipeline_name": "test: k", SESSION: session }),
            ),
            event(EventKind::NodeStarted, Some(HOSTED_NODE), json!({})),
            event(EventKind::NodeStopped, Some(HOSTED_NODE), json!({})),
            event(
                EventKind::RunHalted,
                None,
                json!({ "message": "cancelled" }),
            ),
        ]
    }

    #[test]
    fn a_relaunch_starts_the_run_again_with_its_agent_not_started() {
        let mut log = halted();
        assert_eq!(project(&log).unwrap().status, RunStatus::Halted);
        let bob = Actor::Identified {
            namespace: "test".into(),
            id: "bob".into(),
        };
        log.push(event(
            EventKind::CommandIssued,
            None,
            json!({ "command": RELAUNCH, "actor": bob }),
        ));
        let run = project(&log).unwrap();
        assert_eq!(run.status, RunStatus::Running);
        assert!(run.nodes.is_empty());
        assert_eq!(run.failure_reason, None);
        assert_eq!(run.completed_at, None);
        assert_eq!(run.session.unwrap().starter, Some(bob));
    }

    #[test]
    fn a_configuration_is_the_agent_of_the_next_launch() {
        let mut log = halted();
        let config = HostedConfig::default().with_model("opus");
        let choice = crate::domain::session_run::agent_choice(&config, "claude");
        let configure = |config: &HostedConfig, choice| {
            event(
                EventKind::CommandIssued,
                None,
                json!({ "command": CONFIGURE, "config": config, "choice": choice }),
            )
        };
        log.push(configure(&config, choice.clone()));
        let run = project(&log).unwrap();
        assert_eq!(run.agent_choice, choice);
        assert_eq!(run.session.as_ref().unwrap().open.config, config);
        log.push(configure(&HostedConfig::default(), None));
        assert_eq!(project(&log).unwrap().agent_choice, None);
    }

    #[test]
    fn another_run_takes_none_of_these_commands() {
        let mut log = halted();
        log[0].payload.as_mut().unwrap()[SESSION] = serde_json::Value::Null;
        log.push(event(
            EventKind::CommandIssued,
            None,
            json!({ "command": RELAUNCH }),
        ));
        assert_eq!(project(&log).unwrap().status, RunStatus::Halted);
    }
}
