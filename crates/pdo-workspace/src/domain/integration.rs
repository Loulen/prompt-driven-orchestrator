//! Whether a line of work reached a branch: the answer git gives about the
//! commits between a fork point and a head, read against the branch they came
//! from (the **Fusion** of a Run, CONTEXT.md « État de fusion d'un Run »).

/// What became of the commits `fork..head` in their source branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Integration {
    /// No commit between the fork point and the head: nothing to integrate.
    NoCommits,
    /// The work is in the source branch, by ancestry (a merge commit, a
    /// fast-forward) or by patch equivalence (a squash, a rebase). `at` is the
    /// commit date (RFC 3339, UTC) of the first commit that integrated it: the
    /// merge commit, the equivalent commit (the last of them after a rebase),
    /// or the head itself after a fast-forward.
    Integrated { at: String },
    /// The source branch does not hold the work.
    NotIntegrated,
}
