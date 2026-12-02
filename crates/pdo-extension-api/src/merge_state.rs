//! The **État de fusion d'un Run** an extension reads through
//! [`Host::run_merge_state`](crate::Host::run_merge_state): for each
//! repository where the Run has commits since its fork point, whether that
//! work is in its source branch and since when; whether the Run left no
//! deliverable; whether it is archived. Read in git at each call, stored
//! nowhere.

use std::future::Future;
use std::pin::Pin;

use serde::{Deserialize, Serialize};

/// The Fusion of a Run, every repository it worked in taken together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum RunMergeStatus {
    /// Every repository where the Run has commits holds them in its source
    /// branch.
    Merged,
    /// At least one repository does not hold the Run's commits.
    NotMerged,
    /// The Run has no commit in any repository (a grilling, a spec): it
    /// left nothing to merge.
    NoDeliverable,
    /// No repository is « not merged », but git cannot tell for one of them
    /// (a repository gone, a branch or a commit not found): never read it as
    /// « not merged ».
    Unreadable,
}

/// The Fusion of a Run in one repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum RepoMergeStatus {
    /// The Run's commits are in the source branch: by ancestry (a merge
    /// commit, a fast-forward) or by patch equivalence (a squash, a rebase).
    Merged,
    NotMerged,
    /// git cannot tell: the repository is gone, or the source branch or the
    /// Run's head does not resolve in it.
    Unreadable,
}

/// The Fusion of a Run in one repository where it has commits (or where git
/// cannot tell whether it has).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RepoMergeState {
    /// The repository, its absolute path on the daemon's host.
    pub repo: String,
    /// The branch the Run forked from in it, its work read against it.
    pub source_branch: String,
    pub status: RepoMergeStatus,
    /// When `merged`: the **Date de fusion**, the commit date (RFC 3339,
    /// UTC) of the first commit that integrated the work (the merge commit,
    /// the equivalent commit, the last one after a rebase, or the Run's head
    /// after a fast-forward).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged_at: Option<String>,
    /// When `unreadable`: why git cannot tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl RepoMergeState {
    /// `repo` holds the Run's work in `source_branch` since `merged_at`.
    pub fn merged(
        repo: impl Into<String>,
        source_branch: impl Into<String>,
        merged_at: impl Into<String>,
    ) -> Self {
        Self::new(repo, source_branch, RepoMergeStatus::Merged).at(merged_at)
    }

    /// `source_branch` of `repo` does not hold the Run's work.
    pub fn not_merged(repo: impl Into<String>, source_branch: impl Into<String>) -> Self {
        Self::new(repo, source_branch, RepoMergeStatus::NotMerged)
    }

    /// git cannot tell, for `reason`.
    pub fn unreadable(
        repo: impl Into<String>,
        source_branch: impl Into<String>,
        reason: impl Into<String>,
    ) -> Self {
        let mut state = Self::new(repo, source_branch, RepoMergeStatus::Unreadable);
        state.reason = Some(reason.into());
        state
    }

    fn new(
        repo: impl Into<String>,
        source_branch: impl Into<String>,
        status: RepoMergeStatus,
    ) -> Self {
        Self {
            repo: repo.into(),
            source_branch: source_branch.into(),
            status,
            merged_at: None,
            reason: None,
        }
    }

    fn at(mut self, merged_at: impl Into<String>) -> Self {
        self.merged_at = Some(merged_at.into());
        self
    }
}

/// The État de fusion of a Run, the answer of
/// [`Host::run_merge_state`](crate::Host::run_merge_state).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RunMergeState {
    pub run_id: String,
    /// The Run's Fusion, every repository taken together: `merged` only when
    /// each of `repos` is.
    pub status: RunMergeStatus,
    /// When `merged`: the latest Date de fusion of its repositories, the day
    /// the whole work was in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged_at: Option<String>,
    /// Whether the Run is **rangé**: archived, its worktree and branch
    /// cleaned. Its Fusion stays readable: its head is the last one its event
    /// log knows.
    pub archived: bool,
    /// One entry per repository where the Run has commits, the primary
    /// first; empty for a Run with `no_deliverable`.
    #[serde(default)]
    pub repos: Vec<RepoMergeState>,
}

impl RunMergeState {
    /// The État de fusion of `run_id` from its `repos`: `no_deliverable`
    /// without any, `not_merged` as soon as one is, else `unreadable` as soon
    /// as one is, else `merged` at the latest of their dates.
    pub fn new(run_id: impl Into<String>, archived: bool, repos: Vec<RepoMergeState>) -> Self {
        let any = |status| repos.iter().any(|r| r.status == status);
        let status = if repos.is_empty() {
            RunMergeStatus::NoDeliverable
        } else if any(RepoMergeStatus::NotMerged) {
            RunMergeStatus::NotMerged
        } else if any(RepoMergeStatus::Unreadable) {
            RunMergeStatus::Unreadable
        } else {
            RunMergeStatus::Merged
        };
        let merged_at = (status == RunMergeStatus::Merged)
            .then(|| repos.iter().filter_map(|r| r.merged_at.clone()).max())
            .flatten();
        Self {
            run_id: run_id.into(),
            status,
            merged_at,
            archived,
            repos,
        }
    }
}

/// The answer of [`Host::run_merge_state`](crate::Host::run_merge_state):
/// the Run's État de fusion, or `None` for a Run the daemon does not know.
/// Await it from a route or a task; from a thread, drive it with
/// `tokio::runtime::Handle::block_on`.
pub type RunMergeStateRead = Pin<Box<dyn Future<Output = Option<RunMergeState>> + Send>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_without_commit_has_no_deliverable() {
        let state = RunMergeState::new("r1", false, Vec::new());
        assert_eq!(state.status, RunMergeStatus::NoDeliverable);
        assert_eq!(state.merged_at, None);
    }

    #[test]
    fn a_run_is_merged_only_when_every_repository_is_at_the_latest_date() {
        let both = RunMergeState::new(
            "r1",
            false,
            vec![
                RepoMergeState::merged("/a", "main", "2026-11-02T10:00:00Z"),
                RepoMergeState::merged("/b", "main", "2026-11-04T10:00:00Z"),
            ],
        );
        assert_eq!(both.status, RunMergeStatus::Merged);
        assert_eq!(both.merged_at.as_deref(), Some("2026-11-04T10:00:00Z"));

        let half = RunMergeState::new(
            "r1",
            true,
            vec![
                RepoMergeState::merged("/a", "main", "2026-11-02T10:00:00Z"),
                RepoMergeState::unreadable("/b", "main", "repository /b not found"),
                RepoMergeState::not_merged("/c", "main"),
            ],
        );
        assert_eq!(half.status, RunMergeStatus::NotMerged);
        assert_eq!(half.merged_at, None);
    }

    #[test]
    fn an_unreadable_repository_is_never_read_as_not_merged() {
        let state = RunMergeState::new(
            "r1",
            false,
            vec![
                RepoMergeState::merged("/a", "main", "2026-11-02T10:00:00Z"),
                RepoMergeState::unreadable("/b", "main", "repository /b not found"),
            ],
        );
        assert_eq!(state.status, RunMergeStatus::Unreadable);
        assert_eq!(state.merged_at, None);
    }

    #[test]
    fn the_merge_state_carries_its_wire_shape_both_ways() {
        let state = RunMergeState::new(
            "r1",
            true,
            vec![
                RepoMergeState::merged("/a", "main", "2026-11-02T10:00:00Z"),
                RepoMergeState::unreadable("/b", "dev", "gone"),
            ],
        );
        let json = serde_json::to_value(&state).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "run_id": "r1",
                "status": "unreadable",
                "archived": true,
                "repos": [
                    { "repo": "/a", "source_branch": "main", "status": "merged",
                      "merged_at": "2026-11-02T10:00:00Z" },
                    { "repo": "/b", "source_branch": "dev", "status": "unreadable",
                      "reason": "gone" },
                ],
            })
        );
        assert_eq!(
            serde_json::from_value::<RunMergeState>(json).unwrap(),
            state
        );
    }
}
