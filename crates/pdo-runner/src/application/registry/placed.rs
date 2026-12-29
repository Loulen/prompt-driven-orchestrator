//! What the registry answers when asked where a Run runs.

use pdo_extension_api::{Assignment, AssignmentRefusal, RunnerId};

/// Where a Run runs, as the registry answers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Affectation {
    /// `None`: the embedded Runner.
    pub runner: Option<RunnerId>,
    /// How its provider names that Runner to people
    /// ([`RunnerProvider::runner_name`]); `None` for the embedded Runner.
    pub name: Option<String>,
}

/// What the registry answers when asked where a Run runs (API 0.46).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Placed {
    /// On a Runner, provided or embedded.
    On(Affectation),
    /// Nowhere yet: every Runner that could carry it is full or away. Why,
    /// in a sentence, when the core knows better than "full": the Runner the
    /// provider named drains (ADR-0133).
    Waits(Option<String>),
    /// Nowhere: no Runner can carry it.
    Refused(AssignmentRefusal),
}

impl Placed {
    /// The embedded Runner.
    pub fn embedded() -> Self {
        Placed::On(Affectation {
            runner: None,
            name: None,
        })
    }

    /// The provided Runner it is on, `None` for the embedded one or nowhere.
    pub fn runner(&self) -> Option<RunnerId> {
        match self {
            Placed::On(affectation) => affectation.runner.clone(),
            Placed::Waits(_) | Placed::Refused(_) => None,
        }
    }
}

/// How `provider` names `id` to people; its id when it panics or names it
/// with nothing.
pub fn runner_name(provider: &dyn pdo_extension_api::RunnerProvider, id: &RunnerId) -> String {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| provider.runner_name(id))) {
        Ok(name) if !name.trim().is_empty() => name,
        _ => id.to_string(),
    }
}

/// Whether the provider refuses the Run even sandboxed; any other answer
/// leaves a sandboxed Run on the embedded Runner.
pub(super) fn refuses_sandboxed(answer: &Assignment) -> bool {
    matches!(answer, Assignment::Refused(refusal) if refusal.sandboxed_too)
}
