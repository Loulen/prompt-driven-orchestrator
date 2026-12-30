//! The workspace, secret and sandbox operations, routed to the Runner of the Run a
//! path belongs to; the reads, always the daemon's (a provided Runner's Run
//! is read from its mirror).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use pdo_workspace::domain::provisioning::{ProvisioningPlan, ProvisioningRules, ScopedRules};

use super::RunnerRegistry;
use crate::application::reads::{GitError, Integration, Reads};
use crate::application::sandboxes::{
    MirrorRequest, SandboxPrepError, SandboxRequest, Sandboxes, TranscriptLocations,
};
use crate::application::secrets::Secrets;
use crate::application::workspaces::{
    DeliverRequest, EnsuredSubWorktree, SubWorktreeState, Workspaces,
};
use crate::application::BoxFuture;
use crate::domain::contract::{SecretValue, Sequenced};

impl Workspaces for RunnerRegistry {
    fn create_worktree(
        &self,
        repo_root: &Path,
        worktree_dir: &Path,
        branch: &str,
        source_ref: &str,
    ) -> anyhow::Result<()> {
        self.of_path(worktree_dir)
            .create_worktree(repo_root, worktree_dir, branch, source_ref)
    }

    fn ensure_sub_worktree(
        &self,
        repo_root: &Path,
        sub_worktree_dir: &Path,
        sub_branch: &str,
        base_branch: &str,
        previous_base_sha: Option<&str>,
    ) -> anyhow::Result<EnsuredSubWorktree> {
        self.of_path(sub_worktree_dir).ensure_sub_worktree(
            repo_root,
            sub_worktree_dir,
            sub_branch,
            base_branch,
            previous_base_sha,
        )
    }

    fn classify_sub_worktree(
        &self,
        repo_root: &Path,
        sub_worktree_dir: &Path,
        sub_branch: &str,
        base_branch: &str,
    ) -> SubWorktreeState {
        self.of_path(sub_worktree_dir).classify_sub_worktree(
            repo_root,
            sub_worktree_dir,
            sub_branch,
            base_branch,
        )
    }

    fn reap_orphan_sub_worktree(
        &self,
        repo_root: &Path,
        sub_worktree_dir: &Path,
        sub_branch: &str,
    ) {
        self.of_path(sub_worktree_dir).reap_orphan_sub_worktree(
            repo_root,
            sub_worktree_dir,
            sub_branch,
        );
    }

    fn create_secondary_snapshot(
        &self,
        secondary_repo: &Path,
        dest_dir: &Path,
        sha: &str,
    ) -> anyhow::Result<()> {
        self.of_path(dest_dir)
            .create_secondary_snapshot(secondary_repo, dest_dir, sha)
    }

    fn remove_secondary_snapshot(&self, secondary_repo: &Path, snapshot_dir: &Path) {
        self.of_path(snapshot_dir)
            .remove_secondary_snapshot(secondary_repo, snapshot_dir);
    }

    fn snapshot_owning_secondary(&self, snapshot_dir: &Path) -> Option<PathBuf> {
        self.embedded.snapshot_owning_secondary(snapshot_dir)
    }

    fn resolve_provisioning(
        &self,
        repository: &Path,
        scoped: &[ScopedRules],
        git_ref: &str,
    ) -> anyhow::Result<ProvisioningPlan> {
        self.embedded
            .resolve_provisioning(repository, scoped, git_ref)
    }

    fn provision_missing(
        &self,
        repository: &Path,
        worktree: &Path,
        plan: &ProvisioningPlan,
    ) -> anyhow::Result<()> {
        self.of_path(worktree)
            .provision_missing(repository, worktree, plan)
    }

    fn provision_node_worktree(
        &self,
        repository: &Path,
        worktree: &Path,
        inherited: &[ScopedRules],
        node_rules: &ProvisioningRules,
        git_ref: &str,
    ) -> anyhow::Result<ProvisioningPlan> {
        self.of_path(worktree)
            .provision_node_worktree(repository, worktree, inherited, node_rules, git_ref)
    }

    fn send_files(&self, run_id: &str, files: &[PathBuf]) -> anyhow::Result<()> {
        self.of_run(run_id).send_files(run_id, files)
    }

    fn deliver_node(&self, request: DeliverRequest) -> BoxFuture<'_, anyhow::Result<Sequenced>> {
        let runner = self.of_run(&request.key.run_id);
        Box::pin(async move { runner.deliver_node(request).await })
    }

    fn remove_run_workspace(&self, repo_root: &Path, run_dir: &Path, run_id: &str) {
        self.of_run(run_id)
            .remove_run_workspace(repo_root, run_dir, run_id);
    }

    /// Always the embedded Runner's: a Run on a provided Runner may have
    /// started there.
    fn remove_private_dir(&self, run_id: &str) -> anyhow::Result<()> {
        self.embedded.remove_private_dir(run_id)
    }

    fn private_dir_left(&self, run_id: &str) -> Option<PathBuf> {
        self.embedded.private_dir_left(run_id)
    }
}

impl Secrets for RunnerRegistry {
    /// On the daemon's machine always, its copy what the next Runner of the
    /// Run is given (a Reprise elsewhere), then on the provided Runner that
    /// holds the Run. A Run given a secret lives: no list said before tidies it.
    fn put_secret(&self, run_id: &str, name: &str, value: &SecretValue) -> anyhow::Result<()> {
        self.revived(run_id);
        self.embedded.put_secret(run_id, name, value)?;
        match self.provided_for(run_id) {
            Some(provided) => provided.put_secret(run_id, name, value),
            None => Ok(()),
        }
    }

    fn secret_names(&self, run_id: &str) -> anyhow::Result<Vec<String>> {
        self.of_run(run_id).secret_names(run_id)
    }

    /// The daemon's copy: a provided Runner erases its own, told that the
    /// Run ended ([`RunTidy`](crate::domain::end_of_run::RunTidy)).
    fn remove_secrets(&self, run_id: &str) -> anyhow::Result<()> {
        self.embedded.remove_secrets(run_id)
    }

    fn secrets_kept(&self, run_id: &str) -> anyhow::Result<Vec<(String, SecretValue)>> {
        self.embedded.secrets_kept(run_id)
    }
}

impl Sandboxes for RunnerRegistry {
    fn home_roots(&self) -> anyhow::Result<(PathBuf, PathBuf)> {
        self.embedded.home_roots()
    }

    fn host_home(&self) -> PathBuf {
        self.embedded.host_home()
    }

    fn prepare_sandbox(
        &self,
        request: SandboxRequest,
        for_nodes: bool,
    ) -> BoxFuture<'_, Result<(), SandboxPrepError>> {
        self.embedded.prepare_sandbox(request, for_nodes)
    }

    fn stage_harness_set(
        &self,
        run_id: &str,
        harness: &str,
        trusted_root: &Path,
    ) -> anyhow::Result<Vec<(String, String)>> {
        self.embedded
            .stage_harness_set(run_id, harness, trusted_root)
    }

    fn binary_in_sandbox(&self, run_id: &str, binary: &str) -> BoxFuture<'_, anyhow::Result<bool>> {
        self.embedded.binary_in_sandbox(run_id, binary)
    }

    fn merge_back_transcripts(&self, run_id: &str) {
        self.embedded.merge_back_transcripts(run_id);
    }

    fn cleanup_sandbox(&self, run_id: &str) {
        self.embedded.cleanup_sandbox(run_id);
    }

    fn remove_container(&self, run_id: &str) {
        self.embedded.remove_container(run_id);
    }

    fn stop_container(&self, run_id: &str) -> BoxFuture<'_, ()> {
        self.embedded.stop_container(run_id)
    }

    fn transcript_locations(&self, run_id: &str, sandboxed: bool) -> TranscriptLocations {
        self.of_run(run_id).transcript_locations(run_id, sandboxed)
    }

    fn mirror_conversations(&self, request: &MirrorRequest) -> anyhow::Result<usize> {
        self.of_run(&request.run_id).mirror_conversations(request)
    }

    fn seal_mirror(&self, run_id: &str) {
        self.of_run(run_id).seal_mirror(run_id);
    }
}

/// Every read is the daemon's: a Run on a provided Runner is read from its
/// mirror, kept up to date after each node.
impl Reads for RunnerRegistry {
    fn rev_parse(&self, repo: &Path, rev: &str) -> Option<String> {
        self.embedded.rev_parse(repo, rev)
    }

    fn rev_parse_verified(&self, dir: &Path, rev: &str) -> anyhow::Result<String> {
        self.embedded.rev_parse_verified(dir, rev)
    }

    fn snapshot_worktree(&self, worktree: &Path) -> Result<String, GitError> {
        self.embedded.snapshot_worktree(worktree)
    }

    fn file_at_ref(&self, repo: &Path, rev: &str, path: &str) -> Result<Vec<u8>, GitError> {
        self.embedded.file_at_ref(repo, rev, path)
    }

    fn is_git_worktree(&self, dir: &Path) -> bool {
        self.embedded.is_git_worktree(dir)
    }

    fn has_tracked_changes(&self, worktree: &Path) -> anyhow::Result<bool> {
        self.embedded.has_tracked_changes(worktree)
    }

    fn branch_is_merged_into(&self, repo: &Path, branch: &str, into: &str) -> bool {
        self.embedded.branch_is_merged_into(repo, branch, into)
    }

    fn diff(&self, repo: &Path, left: &str, right: &str) -> anyhow::Result<Result<String, String>> {
        self.embedded.diff(repo, left, right)
    }

    fn diff_numstat(&self, repo: &Path, range: &str) -> Option<String> {
        self.embedded.diff_numstat(repo, range)
    }

    fn tracked_paths(&self, dir: &Path, rel: &str, modified: bool) -> Option<HashSet<PathBuf>> {
        self.embedded.tracked_paths(dir, rel, modified)
    }

    fn count_commits(&self, repo: &Path, from: &str, to: &str) -> Option<u32> {
        self.embedded.count_commits(repo, from, to)
    }

    fn last_fetch_at(&self, repo: &Path) -> Option<String> {
        self.embedded.last_fetch_at(repo)
    }

    fn ref_exists(&self, repo: &Path, fullref: &str) -> bool {
        self.embedded.ref_exists(repo, fullref)
    }

    fn upstream_of(&self, repo: &Path, branch: &str) -> Option<String> {
        self.embedded.upstream_of(repo, branch)
    }

    fn validate_target_repo(&self, path: &str) -> Result<PathBuf, String> {
        self.embedded.validate_target_repo(path)
    }

    fn validate_source_branch(&self, repo: &Path, branch: &str) -> Result<(), String> {
        self.embedded.validate_source_branch(repo, branch)
    }

    fn integration(
        &self,
        repo: &Path,
        fork: &str,
        head: &str,
        source: &str,
    ) -> Result<Integration, String> {
        self.embedded.integration(repo, fork, head, source)
    }

    fn merge_base(&self, repo: &Path, a: &str, b: &str) -> Option<String> {
        self.embedded.merge_base(repo, a, b)
    }

    fn current_branch(&self, repo: &Path) -> Option<String> {
        self.embedded.current_branch(repo)
    }

    fn refs_containing(&self, repo: &Path, commit: &str) -> Result<Vec<String>, String> {
        self.embedded.refs_containing(repo, commit)
    }

    fn commits_between(
        &self,
        repo: &Path,
        fork: &str,
        head: &str,
    ) -> Result<Vec<(String, String)>, String> {
        self.embedded.commits_between(repo, fork, head)
    }

    fn uncommitted_paths(&self, worktree: &Path) -> Result<Vec<String>, String> {
        self.embedded.uncommitted_paths(worktree)
    }
}
