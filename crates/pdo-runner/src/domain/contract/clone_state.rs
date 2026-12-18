//! The state of a Run's cloned workspace on a provided Runner (revision 9):
//! what its clone holds that the Run's remote does not, read by the
//! **Travail retenu** before an archive deletes it.

use serde::{Deserialize, Serialize};

/// A commit of the clone the Run's remote does not hold.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloneCommit {
    pub sha: String,
    pub subject: String,
}

/// What a Run's clone holds that its remote does not: the answer to
/// [`RunnerRequest::CloneState`](super::RunnerRequest::CloneState). Empty for
/// a clean clone, or a Run the Runner holds no clone of.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloneState {
    /// The paths no worktree of the clone committed, from the run dir
    /// (`worktree/…`, `nodes/<node>/iter-<n>/…`, `repos/<alias>/…`).
    #[serde(default)]
    pub files: Vec<String>,
    /// How many more uncommitted files the clone holds than `files` names.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub more_files: usize,
    /// The commits of its worktrees never pushed, newest first.
    #[serde(default)]
    pub commits: Vec<CloneCommit>,
    /// Why git could not tell, at any step: never read as clean.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unreadable: Option<String>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl CloneState {
    /// Whether the clone holds nothing its remote does not.
    pub fn is_clean(&self) -> bool {
        self.files.is_empty()
            && self.more_files == 0
            && self.commits.is_empty()
            && self.unreadable.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clone_state_round_trips_and_an_empty_answer_is_clean() {
        let state = CloneState {
            files: vec!["worktree/notes.txt".into()],
            commits: vec![CloneCommit {
                sha: "abc".into(),
                subject: "work".into(),
            }],
            more_files: 2,
            unreadable: None,
        };
        let json = serde_json::to_string(&state).unwrap();
        assert_eq!(serde_json::from_str::<CloneState>(&json).unwrap(), state);
        assert!(!state.is_clean());
        let empty: CloneState = serde_json::from_str("{}").unwrap();
        assert!(empty.is_clean());
        let unreadable = CloneState {
            unreadable: Some("no HEAD".into()),
            ..CloneState::default()
        };
        assert!(!unreadable.is_clean());
    }
}
