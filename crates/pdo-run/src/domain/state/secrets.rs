//! The Secrets confiés of a Run (CONTEXT.md), as its log says them: their
//! names, never a value.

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

impl RunSecrets {
    /// Whether the Run was never given any.
    pub fn is_empty(&self) -> bool {
        self.given.is_empty() && self.erased.is_empty()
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
    }

    /// The Run ended: its secrets are erased.
    pub fn erase(&mut self) {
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
