//! The read-only probes a Runner answers: the refs, diffs and files of the
//! workspaces it holds. Nothing here changes a workspace.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub use pdo_workspace::domain::integration::Integration;

/// Why a git read failed.
pub use pdo_workspace::adapters::git::revisions::GitError;

/// What the decision side reads from a Runner's workspaces.
pub trait Reads: Send + Sync {
    /// The commit `rev` names in `repo`, `None` when it names none.
    fn rev_parse(&self, repo: &Path, rev: &str) -> Option<String>;

    /// The single commit `rev` names, or why it names no single one.
    fn rev_parse_verified(&self, dir: &Path, rev: &str) -> anyhow::Result<String>;

    /// A tree id of the worktree's current content (index and working copy).
    fn snapshot_worktree(&self, worktree: &Path) -> Result<String, GitError>;

    /// The bytes of `path` at `rev`.
    fn file_at_ref(&self, repo: &Path, rev: &str, path: &str) -> Result<Vec<u8>, GitError>;

    /// Whether `dir` is inside a git worktree.
    fn is_git_worktree(&self, dir: &Path) -> bool;

    /// Whether the worktree has uncommitted changes to tracked files.
    fn has_tracked_changes(&self, worktree: &Path) -> anyhow::Result<bool>;

    /// Whether `branch`'s tip is an ancestor of `into`.
    fn branch_is_merged_into(&self, repo: &Path, branch: &str, into: &str) -> bool;

    /// The unified diff `left..right`, the Run's `.pdo/` excluded. `Err`
    /// carries git's stderr.
    fn diff(&self, repo: &Path, left: &str, right: &str) -> anyhow::Result<Result<String, String>>;

    /// `git diff --numstat` over `range`, the Run's `.pdo/` excluded; `None`
    /// when uncomputable.
    fn diff_numstat(&self, repo: &Path, range: &str) -> Option<String>;

    /// The files git tracks under `rel` in `dir` (absolute paths), and with
    /// `modified` only those whose working copy differs; `None` outside a
    /// repository.
    fn tracked_paths(&self, dir: &Path, rel: &str, modified: bool) -> Option<HashSet<PathBuf>>;

    /// Commits in `from..to`.
    fn count_commits(&self, repo: &Path, from: &str, to: &str) -> Option<u32>;

    /// When the repository last fetched.
    fn last_fetch_at(&self, repo: &Path) -> Option<String>;

    /// Whether the full ref exists.
    fn ref_exists(&self, repo: &Path, fullref: &str) -> bool;

    /// The upstream of `branch`.
    fn upstream_of(&self, repo: &Path, branch: &str) -> Option<String>;

    /// `path` is a git repository, as a Run's repository must be.
    fn validate_target_repo(&self, path: &str) -> Result<PathBuf, String>;

    /// `branch` exists in `repo`, local or remote-tracking.
    fn validate_source_branch(&self, repo: &Path, branch: &str) -> Result<(), String>;

    /// What became of `fork..head` in `source`, inside `repo` (the État de
    /// fusion of a Run there): by ancestry, else by patch equivalence. `Err`
    /// names why git cannot tell, never « not integrated » for want of an
    /// answer.
    fn integration(
        &self,
        repo: &Path,
        fork: &str,
        head: &str,
        source: &str,
    ) -> Result<Integration, String>;

    /// The best common ancestor of `a` and `b` in `repo`.
    fn merge_base(&self, repo: &Path, a: &str, b: &str) -> Option<String>;

    /// The branch `repo` has checked out; `None` when detached or unreadable.
    fn current_branch(&self, repo: &Path) -> Option<String>;

    /// The local and remote-tracking branches whose history holds `commit`,
    /// by full name; `Err` says why git cannot tell (the Travail retenu).
    fn refs_containing(&self, repo: &Path, commit: &str) -> Result<Vec<String>, String>;

    /// The commits `fork..head`, newest first: `(sha, subject)`.
    fn commits_between(
        &self,
        repo: &Path,
        fork: &str,
        head: &str,
    ) -> Result<Vec<(String, String)>, String>;

    /// The paths `worktree` has not committed (staged, modified, untracked
    /// and not ignored), the Run's `.pdo/` left out.
    fn uncommitted_paths(&self, worktree: &Path) -> Result<Vec<String>, String>;
}

/// A ref is safe to hand git: not an option, no whitespace.
pub use pdo_workspace::adapters::git::revisions::{is_safe_path, is_safe_ref};
