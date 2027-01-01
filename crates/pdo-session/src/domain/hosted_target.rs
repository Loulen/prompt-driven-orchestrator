//! What the Operations on a session are asked on: the session itself, in its
//! Projet; for the Agent de support, its person's session
//! ([`support_session_name_of`](super::names::support_session_name_of)), in no
//! Projet, whatever Run executes it. So who may read, ask or close it stays
//! decided on one name from one Run to the next.

use pdo_extension_api::{SessionKind, SessionRef};
use pdo_kernel::{Operation, ResourceKind, Verb};

use super::hosted::FORGET;
use super::set_aside::{RESUME, SET_ASIDE};
use super::support::SUPPORT_OPENER;

/// The action of the `session` Operation that types a question into an Agent
/// de support: every gesture that drives it, but its terminal's.
pub const ASK: &str = "ask";

/// The gestures on a session that are, on an Agent de support, a question to
/// it.
const DRIVING: [&str; 7] = [
    "type",
    "wait_user",
    "zoom",
    "configure",
    "relaunch",
    RESUME,
    SET_ASIDE,
];

/// The session its Operations are asked on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostedTarget {
    name: String,
    extension: String,
    key: String,
    project: Option<String>,
}

impl HostedTarget {
    /// That of the session named `id` which `extension` opened under `key`, in
    /// `project`.
    pub fn new(id: &str, extension: &str, key: &str, project: Option<&str>) -> Self {
        Self {
            name: id.to_string(),
            extension: extension.to_string(),
            key: key.to_string(),
            project: project.map(str::to_string),
        }
    }

    /// Whether it is an Agent de support.
    pub fn is_support(&self) -> bool {
        self.extension == SUPPORT_OPENER
    }

    /// `verb` on it.
    pub fn operation(&self, verb: Verb) -> Operation {
        if self.is_support() {
            return Operation::new(ResourceKind::Session, on_support(verb)).on(&self.key);
        }
        Operation::new(ResourceKind::Session, verb)
            .on(&self.name)
            .in_projects(self.project.clone())
    }

    /// The session, as the extensions see it.
    pub fn session_ref(&self) -> SessionRef {
        match self.is_support() {
            true => SessionRef::new(&self.key, SessionKind::SupportAgent),
            false => SessionRef::new(&self.name, SessionKind::Hosted)
                .hosted_by(&self.extension, &self.key),
        }
    }
}

/// `verb`, a gesture on a session, as the Agent de support's Operations say
/// it. Those of its terminal are any session's.
fn on_support(verb: Verb) -> Verb {
    match &verb {
        Verb::Action(action) if action == "terminate" || action == FORGET => Verb::Delete,
        Verb::Action(action) if DRIVING.contains(&action.as_str()) => Verb::Action(ASK.into()),
        _ => verb,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action(name: &str) -> Verb {
        Verb::Action(name.into())
    }

    #[test]
    fn a_session_of_an_extension_is_asked_on_itself_in_its_projet() {
        let target = HostedTarget::new("pdo-r1-s-iter-1", "test", "k", Some("p1"));
        let asked = target.operation(action("terminate"));
        assert_eq!(asked.target.as_deref(), Some("pdo-r1-s-iter-1"));
        assert_eq!(asked.verb, action("terminate"));
        assert_eq!(asked.projects, ["p1"]);
        assert_eq!(target.session_ref().id, "pdo-r1-s-iter-1");
    }

    #[test]
    fn the_support_agent_is_asked_on_its_persons_session_whatever_its_run() {
        let target = HostedTarget::new("pdo-r1-s-iter-1", SUPPORT_OPENER, "pdo-support-a1", None);
        for (gesture, asked) in [
            (Verb::Read, Verb::Read),
            (action("terminate"), Verb::Delete),
            (action(FORGET), Verb::Delete),
            (action("resume"), action("ask")),
            (action("zoom"), action("ask")),
            (action("wait_user"), action("ask")),
            (action("attach"), action("attach")),
        ] {
            let operation = target.operation(gesture);
            assert_eq!(operation.verb, asked);
            assert_eq!(operation.target.as_deref(), Some("pdo-support-a1"));
            assert!(operation.projects.is_empty());
        }
        let session = target.session_ref();
        assert_eq!(session.id, "pdo-support-a1");
        assert_eq!(session.kind, SessionKind::SupportAgent);
    }
}
