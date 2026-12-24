//! The Secrets confiés of a Run (CONTEXT.md), as its log says them: their
//! names, never a value; and what became of those its nodes requested.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::domain::event::Event;

/// The secrets a Run was given.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RunSecrets {
    /// Those its nodes can use, in the order they were given.
    #[serde(default)]
    pub given: Vec<GivenSecret>,
    /// The names of those erased when the Run ended, and not given again
    /// since: a Run reopened has them no more.
    #[serde(default)]
    pub erased: Vec<String>,
    /// Those its nodes requested, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<SecretRequest>>", optional)]
    pub requests: Vec<SecretRequest>,
}

/// One secret its nodes can use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct GivenSecret {
    pub name: String,
    pub given_at: String,
    /// Who gave it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub given_by: Option<pdo_kernel::Actor>,
}

/// A secret the agent of a node requested (`pdo secret request`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SecretRequest {
    pub name: String,
    pub node_id: String,
    pub iter: i64,
    pub requested_at: String,
    pub state: SecretRequestState,
    /// When it left `open`, and by whom when a person closed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub settled_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub settled_by: Option<pdo_kernel::Actor>,
}

/// What became of a requested secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum SecretRequestState {
    /// Its node waits for it.
    Open,
    /// The Run was given it, by the card or on the command line.
    Given,
    /// A person refused it.
    Refused,
    /// Its node went on, or ended, without either.
    Unanswered,
}

impl RunSecrets {
    /// Whether there is nothing to say of them.
    pub fn is_empty(&self) -> bool {
        self.never_given() && self.requests.is_empty()
    }

    /// Whether the Run was never given any.
    pub fn never_given(&self) -> bool {
        self.given.is_empty() && self.erased.is_empty()
    }

    /// Whether its nodes can use the secret `name`.
    pub fn has(&self, name: &str) -> bool {
        self.given.iter().any(|secret| secret.name == name)
    }

    /// What iteration `iter` of `node_id` still waits for.
    pub fn open_request(&self, node_id: &str, iter: i64) -> Option<&SecretRequest> {
        self.requests.iter().find(|request| {
            request.state == SecretRequestState::Open
                && request.node_id == node_id
                && request.iter == iter
        })
    }

    /// What `(node_id, iter)` requested last.
    pub fn last_request(&self, node_id: &str, iter: i64) -> Option<&SecretRequest> {
        let mut requests = self.requests.iter().rev();
        requests.find(|request| request.node_id == node_id && request.iter == iter)
    }

    /// The node of `event` requested the secret `name`; said again while it
    /// waits for it (a Reprise), it is the same request.
    pub fn request(&mut self, name: &str, node_id: &str, iter: i64, event: &Event) {
        let open = self.open_request(node_id, iter);
        if open.is_some_and(|request| request.name == name) {
            return;
        }
        self.requests.push(SecretRequest {
            name: name.to_string(),
            node_id: node_id.to_string(),
            iter,
            requested_at: event.ts.clone(),
            state: SecretRequestState::Open,
            settled_at: None,
            settled_by: None,
        });
    }

    /// `event` closed as `state` the open requests `which` picks.
    pub fn settle(
        &mut self,
        event: &Event,
        state: SecretRequestState,
        which: impl Fn(&SecretRequest) -> bool,
    ) {
        for request in &mut self.requests {
            if request.state == SecretRequestState::Open && which(request) {
                request.state = state;
                request.settled_at = Some(event.ts.clone());
                request.settled_by = event.actor();
            }
        }
    }

    /// The secret a `RunSecretGiven` names; one without a name says nothing.
    pub fn give(&mut self, event: &Event) {
        let name = event.payload.as_ref().and_then(|p| p["name"].as_str());
        let Some(name) = name else { return };
        self.given.retain(|secret| secret.name != name);
        self.erased.retain(|erased| erased != name);
        self.given.push(GivenSecret {
            name: name.to_string(),
            given_at: event.ts.clone(),
            given_by: event.actor(),
        });
        self.settle(event, SecretRequestState::Given, |asked| asked.name == name);
    }

    /// The Run ended by `event`: its secrets are erased, no request waits.
    pub fn erase(&mut self, event: &Event) {
        self.settle(event, SecretRequestState::Unanswered, |_| true);
        self.erased
            .extend(self.given.drain(..).map(|secret| secret.name));
    }
}

#[cfg(test)]
mod tests {
    use crate::domain::event::{Event, EventKind};
    use crate::domain::projection::project;
    use crate::domain::state::{RunSecrets, RunStatus};

    fn event(kind: EventKind, payload: Option<serde_json::Value>) -> Event {
        Event {
            id: None,
            run_id: "r1".into(),
            ts: "2026-12-24T10:00:00Z".into(),
            kind,
            node_id: None,
            iter: None,
            payload,
        }
    }

    fn started() -> Event {
        let payload = serde_json::json!({ "pipeline_name": "p" });
        event(EventKind::RunStarted, Some(payload))
    }

    fn given(name: &str) -> Event {
        let payload = serde_json::json!({ "name": name });
        event(EventKind::RunSecretGiven, Some(payload))
    }

    fn names(secrets: &RunSecrets) -> (Vec<&str>, Vec<&str>) {
        (
            secrets.given.iter().map(|s| s.name.as_str()).collect(),
            secrets.erased.iter().map(String::as_str).collect(),
        )
    }

    #[test]
    fn a_run_lists_the_secrets_it_was_given_each_once() {
        let state = project(&[started(), given("A"), given("B"), given("A")]).unwrap();
        assert_eq!(names(&state.secrets), (vec!["B", "A"], vec![]));
        assert_eq!(state.status, RunStatus::Running);
    }

    #[test]
    fn a_run_that_ends_has_them_no_more_even_reopened_until_given_again() {
        let mut events = vec![started(), given("A"), given("B")];
        events.push(event(EventKind::RunFailed, None));
        let ended = project(&events).unwrap();
        assert_eq!(names(&ended.secrets), (vec![], vec!["A", "B"]));

        let reopen = serde_json::json!({ "command": "reopen_run" });
        events.push(event(EventKind::CommandIssued, Some(reopen)));
        events.push(given("B"));
        let reopened = project(&events).unwrap();
        assert_eq!(reopened.status, RunStatus::Running);
        assert_eq!(names(&reopened.secrets), (vec!["B"], vec!["A"]));
    }

    #[test]
    fn one_given_as_the_run_ended_is_erased_too() {
        let ended = event(EventKind::RunArchived, None);
        let state = project(&[started(), ended, given("A")]).unwrap();
        assert_eq!(names(&state.secrets), (vec![], vec!["A"]));
    }

    #[test]
    fn a_run_given_none_says_nothing_of_it() {
        let state = project(&[started()]).unwrap();
        let wire = serde_json::to_value(&state).unwrap();
        assert!(wire.get("secrets").is_none(), "{wire}");
    }
}
