//! The refusal of a Run by a Runner provider
//! ([`Assignment::Refused`](crate::Assignment::Refused), API 0.46).

/// Why a provider refuses a Run (API 0.46): a stable code a program branches
/// on, the reason a person reads, and what they can do about it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct AssignmentRefusal {
    /// A stable code (`snake_case`), chosen by the provider.
    pub code: String,
    /// Why, in a sentence a person reads where the creation was asked (an
    /// error of `pdo run create`, a fire of a Trigger, the New Run form).
    pub reason: String,
    /// What to do about it, if anything can be done.
    pub remedy: Option<String>,
    /// Whether it holds for a sandboxed Run too (contract 1.8). By default the
    /// core ignores the refusal of a sandboxed Run and keeps it on the embedded
    /// Runner: set it when the reason does not depend on the Runner (nothing to
    /// run its agents with, for instance).
    pub sandboxed_too: bool,
}

impl AssignmentRefusal {
    pub fn new(code: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            reason: reason.into(),
            remedy: None,
            sandboxed_too: false,
        }
    }

    pub fn with_remedy(mut self, remedy: impl Into<String>) -> Self {
        self.remedy = Some(remedy.into());
        self
    }

    /// Refuses a sandboxed Run too ([`sandboxed_too`](Self::sandboxed_too)).
    pub fn for_sandboxed_too(mut self) -> Self {
        self.sandboxed_too = true;
        self
    }
}
