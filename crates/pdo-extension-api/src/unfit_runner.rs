//! A Runner the core knows cannot carry a Run
//! ([`AssignmentRequest::unfit`](crate::AssignmentRequest::unfit), contract 1.11).

use crate::RunnerId;

/// A Runner that cannot carry the Run being assigned, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct UnfitRunner {
    pub runner: RunnerId,
    /// Why, as a clause a person reads after the Runner's name (« its pdo is
    /// too old for a Run without a repository (…) »).
    pub why: String,
}

impl UnfitRunner {
    pub fn new(runner: RunnerId, why: impl Into<String>) -> Self {
        Self {
            runner,
            why: why.into(),
        }
    }
}
