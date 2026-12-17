//! What a provided Runner leaves to the daemon: no sandbox, and every read
//! answered by the mirror.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::anyhow;

use super::RemoteRunner;
use crate::application::reads::{GitError, Integration, Reads};
use crate::application::sandboxes::{
    HarnessStores, SandboxPrepError, SandboxRequest, Sandboxes, TranscriptLocations,
};
use crate::application::BoxFuture;

impl Sandboxes for RemoteRunner {
    fn home_roots(&self) -> anyhow::Result<(PathBuf, PathBuf)> {
        self.wiring.local.home_roots()
    }

    fn host_home(&self) -> PathBuf {
        self.wiring.local.host_home()
    }

    fn prepare_sandbox(
        &self,
        _request: SandboxRequest,
        _for_nodes: bool,
    ) -> BoxFuture<'_, Result<(), SandboxPrepError>> {
        let id = self.id.clone();
        Box::pin(async move {
            Err(SandboxPrepError::Unresolvable(anyhow!(
                "the Runner `{id}` an extension provides hosts no sandbox"
            )))
        })
    }

    fn stage_harness_set(
        &self,
        _run_id: &str,
        _harness: &str,
        _trusted_root: &Path,
    ) -> anyhow::Result<Vec<(String, String)>> {
        Ok(Vec::new())
    }

    fn binary_in_sandbox(
        &self,
        _run_id: &str,
        _binary: &str,
    ) -> BoxFuture<'_, anyhow::Result<bool>> {
        Box::pin(async { Ok(false) })
    }

    fn merge_back_transcripts(&self, _run_id: &str) {}

    fn cleanup_sandbox(&self, _run_id: &str) {}

    fn remove_container(&self, _run_id: &str) {}

    /// The mirror's copy of the transcripts the Fins de nœud carried.
    fn transcript_locations(&self, run_id: &str, sandboxed: bool) -> TranscriptLocations {
        match self.placement(run_id) {
            Ok(p) => {
                let root = Self::mirror_transcripts(&p.daemon_root, run_id);
                TranscriptLocations {
                    stores: HarnessStores::from_home(&root),
                    projects_root: root,
                }
            }
            Err(_) => self.wiring.local.transcript_locations(run_id, sandboxed),
        }
    }
}

/// Every read is the mirror's.
impl Reads for RemoteRunner {
    fn rev_parse(&self, repo: &Path, rev: &str) -> Option<String> {
        self.wiring.local.rev_parse(repo, rev)
    }

    fn rev_parse_verified(&self, dir: &Path, rev: &str) -> anyhow::Result<String> {
        self.wiring.local.rev_parse_verified(dir, rev)
    }

    fn snapshot_worktree(&self, worktree: &Path) -> Result<String, GitError> {
        self.wiring.local.snapshot_worktree(worktree)
    }

    fn file_at_ref(&self, repo: &Path, rev: &str, path: &str) -> Result<Vec<u8>, GitError> {
        self.wiring.local.file_at_ref(repo, rev, path)
    }

    fn is_git_worktree(&self, dir: &Path) -> bool {
        self.wiring.local.is_git_worktree(dir)
    }

    fn has_tracked_changes(&self, worktree: &Path) -> anyhow::Result<bool> {
        self.wiring.local.has_tracked_changes(worktree)
    }

    fn branch_is_merged_into(&self, repo: &Path, branch: &str, into: &str) -> bool {
        self.wiring.local.branch_is_merged_into(repo, branch, into)
    }

    fn diff(&self, repo: &Path, left: &str, right: &str) -> anyhow::Result<Result<String, String>> {
        self.wiring.local.diff(repo, left, right)
    }

    fn diff_numstat(&self, repo: &Path, range: &str) -> Option<String> {
        self.wiring.local.diff_numstat(repo, range)
    }

    fn tracked_paths(&self, dir: &Path, rel: &str, modified: bool) -> Option<HashSet<PathBuf>> {
        self.wiring.local.tracked_paths(dir, rel, modified)
    }

    fn count_commits(&self, repo: &Path, from: &str, to: &str) -> Option<u32> {
        self.wiring.local.count_commits(repo, from, to)
    }

    fn last_fetch_at(&self, repo: &Path) -> Option<String> {
        self.wiring.local.last_fetch_at(repo)
    }

    fn ref_exists(&self, repo: &Path, fullref: &str) -> bool {
        self.wiring.local.ref_exists(repo, fullref)
    }

    fn upstream_of(&self, repo: &Path, branch: &str) -> Option<String> {
        self.wiring.local.upstream_of(repo, branch)
    }

    fn validate_target_repo(&self, path: &str) -> Result<PathBuf, String> {
        self.wiring.local.validate_target_repo(path)
    }

    fn validate_source_branch(&self, repo: &Path, branch: &str) -> Result<(), String> {
        self.wiring.local.validate_source_branch(repo, branch)
    }

    fn integration(
        &self,
        repo: &Path,
        fork: &str,
        head: &str,
        source: &str,
    ) -> Result<Integration, String> {
        self.wiring.local.integration(repo, fork, head, source)
    }

    fn merge_base(&self, repo: &Path, a: &str, b: &str) -> Option<String> {
        self.wiring.local.merge_base(repo, a, b)
    }

    fn current_branch(&self, repo: &Path) -> Option<String> {
        self.wiring.local.current_branch(repo)
    }

    fn refs_containing(&self, repo: &Path, commit: &str) -> Result<Vec<String>, String> {
        self.wiring.local.refs_containing(repo, commit)
    }

    fn commits_between(
        &self,
        repo: &Path,
        fork: &str,
        head: &str,
    ) -> Result<Vec<(String, String)>, String> {
        self.wiring.local.commits_between(repo, fork, head)
    }

    fn uncommitted_paths(&self, worktree: &Path) -> Result<Vec<String>, String> {
        self.wiring.local.uncommitted_paths(worktree)
    }
}
