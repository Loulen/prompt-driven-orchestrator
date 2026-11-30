//! The sub-worktree states of the workspace context, as the runner contract
//! carries them across a process boundary ([`WireEnsured`],
//! [`WireSubWorktreeState`]).

use pdo_workspace::adapters::git::worktrees::{EnsuredSubWorktree, SubWorktreeState};

use crate::domain::contract::wire::{WireEnsured, WireSubWorktreeState};

impl From<&SubWorktreeState> for WireSubWorktreeState {
    fn from(state: &SubWorktreeState) -> Self {
        match state {
            SubWorktreeState::Absent => Self::Absent,
            SubWorktreeState::Reusable {
                has_work,
                base_moved,
                interrupted_git_ops,
            } => Self::Reusable {
                has_work: *has_work,
                base_moved: *base_moved,
                interrupted_git_ops: interrupted_git_ops.clone(),
            },
            SubWorktreeState::Recyclable { detail } => Self::Recyclable {
                detail: detail.clone(),
            },
            SubWorktreeState::Occupied { detail } => Self::Occupied {
                detail: detail.clone(),
            },
        }
    }
}

impl From<WireSubWorktreeState> for SubWorktreeState {
    fn from(state: WireSubWorktreeState) -> Self {
        match state {
            WireSubWorktreeState::Absent => Self::Absent,
            WireSubWorktreeState::Reusable {
                has_work,
                base_moved,
                interrupted_git_ops,
            } => Self::Reusable {
                has_work,
                base_moved,
                interrupted_git_ops,
            },
            WireSubWorktreeState::Recyclable { detail } => Self::Recyclable { detail },
            WireSubWorktreeState::Occupied { detail } => Self::Occupied { detail },
        }
    }
}

impl From<&EnsuredSubWorktree> for WireEnsured {
    fn from(ensured: &EnsuredSubWorktree) -> Self {
        Self {
            entry_state: (&ensured.entry_state).into(),
            created: ensured.created,
            base_sha: ensured.base_sha.clone(),
        }
    }
}

impl From<WireEnsured> for EnsuredSubWorktree {
    fn from(ensured: WireEnsured) -> Self {
        Self {
            entry_state: ensured.entry_state.into(),
            created: ensured.created,
            base_sha: ensured.base_sha,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sub_worktree_state_survives_the_wire() {
        let state = SubWorktreeState::Reusable {
            has_work: true,
            base_moved: false,
            interrupted_git_ops: vec!["index.lock".into()],
        };
        let wire: WireSubWorktreeState = (&state).into();
        let json = serde_json::to_value(&wire).unwrap();
        let back: WireSubWorktreeState = serde_json::from_value(json).unwrap();
        assert_eq!(SubWorktreeState::from(back), state);
    }
}
