//! What the registry answers when asked where a Run runs.

use pdo_extension_api::{AssignmentRefusal, RunnerId};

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
    /// Nowhere yet: every Runner that could carry it is full or away.
    Waits,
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
            Placed::Waits | Placed::Refused(_) => None,
        }
    }
}
