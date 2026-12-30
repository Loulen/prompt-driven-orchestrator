//! What the agent of a node that requested a **Secret confié** is told once a
//! person gave or refused it: its name, never its value.

use crate::domain::state::{NodeState, NodeStatus, RunState, SecretRequestState};

/// Whether iteration `iter` of `node` waits for the secret `name`.
pub fn awaits(node: &NodeState, iter: i64, name: &str) -> bool {
    node.iter == iter && awaited(node) == Some(name)
}

/// The secret `node` waits for.
fn awaited(node: &NodeState) -> Option<&str> {
    let wait = node.awaiting.as_ref()?;
    (node.status == NodeStatus::AwaitingUser)
        .then_some(wait.secret.as_deref())
        .flatten()
}

/// What the agent of `node_id` reads when it resumes: what became of the
/// secret it waits for, `None` while nobody said.
pub fn news(run: &RunState, node_id: &str) -> Option<String> {
    let node = run.nodes.get(node_id)?;
    let name = awaited(node)?;
    if run.secrets.has(name) {
        return Some(given_message(name));
    }
    let request = run.secrets.last_request(node_id, node.iter)?;
    (request.name == name && request.state == SecretRequestState::Refused)
        .then(|| refused_message(name))
}

pub fn given_message(name: &str) -> String {
    format!(
        "The secret {name} was given to this Run. Use it with \
         `pdo secret exec {name} -- <command>`, never print it, and carry on with your task."
    )
}

pub fn refused_message(name: &str) -> String {
    format!(
        "The secret {name} was refused: this Run does not get it. Continue without it, and say \
         in your result what could not be done. Do not ask for its value in the conversation."
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::domain::event::{Event, EventKind};
    use crate::domain::projection::project;

    fn news_after(events: &[(EventKind, serde_json::Value)]) -> Option<String> {
        let started = [
            (EventKind::RunStarted, json!({ "pipeline_name": "p" })),
            (EventKind::NodeStarted, json!({})),
            (
                EventKind::NodeAwaitingUser,
                pdo_session::domain::secret_request::request_payload("DEMO"),
            ),
            (
                EventKind::RunSetAside,
                json!({ "nodes": [{ "node_id": "a", "iter": 1 }] }),
            ),
        ];
        let events: Vec<Event> = started
            .iter()
            .chain(events)
            .map(|(kind, payload)| Event {
                id: None,
                run_id: "r1".into(),
                ts: "2026-12-24T10:00:00Z".into(),
                kind: kind.clone(),
                node_id: format!("{kind:?}").starts_with("Node").then(|| "a".into()),
                iter: Some(1),
                payload: Some(payload.clone()),
            })
            .collect();
        news(&project(&events).unwrap(), "a")
    }

    #[test]
    fn a_node_set_aside_learns_what_became_of_the_secret_it_waits_for() {
        let given = (EventKind::RunSecretGiven, json!({ "name": "DEMO" }));
        let other = (EventKind::RunSecretGiven, json!({ "name": "OTHER" }));
        let secret = json!({ "node_id": "a", "iter": 1, "name": "DEMO" });
        let refused = (
            EventKind::RunResumeAsked,
            json!({ "source": "secret_refused", "secret": secret }),
        );
        assert_eq!(news_after(&[]), None);
        assert_eq!(news_after(&[other]), None);
        assert_eq!(
            news_after(std::slice::from_ref(&given)),
            Some(given_message("DEMO"))
        );
        assert_eq!(
            news_after(std::slice::from_ref(&refused)),
            Some(refused_message("DEMO"))
        );
        // Given on the command line after a refusal: the Run has it.
        assert_eq!(news_after(&[refused, given]), Some(given_message("DEMO")));
    }
}
