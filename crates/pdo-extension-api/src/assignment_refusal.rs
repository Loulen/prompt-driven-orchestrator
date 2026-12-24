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
}

impl AssignmentRefusal {
    pub fn new(code: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            reason: reason.into(),
            remedy: None,
        }
    }

    pub fn with_remedy(mut self, remedy: impl Into<String>) -> Self {
        self.remedy = Some(remedy.into());
        self
    }
}
