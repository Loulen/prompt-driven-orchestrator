//! The workspace operations of a Runner: the Run's worktree, the isolated
//! nodes' sub-worktrees, the secondary snapshots, the provisioning, the
//! delivery of a Tentative's work and the removal of it all.

use std::path::{Path, PathBuf};

use pdo_workspace::domain::commit_identity::CommitIdentity;
use pdo_workspace::domain::provisioning::{ProvisioningPlan, ProvisioningRules, ScopedRules};
use pdo_workspace::domain::worktree_layout::DeliveryNames;

use super::BoxFuture;
use crate::domain::contract::{AttemptKey, Sequenced};

/// The values the workspace operations answer with. Today the embedded
/// Runner's own; a Runner across a wire carries them as contract messages.
pub use pdo_workspace::adapters::git::worktrees::{
    EnsuredSubWorktree, SubWorktreeState, ADOPTION_RULE,
};

/// The delivery of one Tentative's work onto the Run's branch.
#[derive(Debug, Clone)]
pub struct DeliverRequest {
    pub key: AttemptKey,
    /// The Run's worktree.
    pub run_worktree: PathBuf,
    /// Where the Tentative worked (the Run's worktree when not isolated).
    pub node_worktree: PathBuf,
    pub isolated: bool,
    /// The node's own branch (isolated only).
    pub sub_branch: String,
    /// The commit the Tentative started from.
    pub spawn_base: Option<String>,
    /// Who signs the delivery commit.
    pub identity: CommitIdentity,
    /// The harness conversation the Tentative pinned, if any: a Runner that
    /// does not share the daemon's disk ships its transcript with the Fin de
    /// nœud.
    pub session_id: Option<String>,
    /// The harness the Tentative was launched with (`None`: `claude`): where
    /// its conversation lives.
    pub harness: Option<String>,
    /// The names the delivery commit is written under (`None`: the legacy
    /// `<node-id> iter-<N>: completed`).
    pub names: Option<DeliveryNames>,
}

/// What the decision side asks of a Runner's workspaces.
pub trait Workspaces: Send + Sync {
    /// Cut the Run's worktree on a new branch from `source_ref`.
    fn create_worktree(
        &self,
        repo_root: &Path,
        worktree_dir: &Path,
        branch: &str,
        source_ref: &str,
    ) -> anyhow::Result<()>;

    /// Make an isolated node's sub-worktree usable, whatever state it is in.
    fn ensure_sub_worktree(
        &self,
        repo_root: &Path,
        sub_worktree_dir: &Path,
        sub_branch: &str,
        base_branch: &str,
        previous_base_sha: Option<&str>,
    ) -> anyhow::Result<EnsuredSubWorktree>;

    /// What state a sub-worktree is in, without touching it.
    fn classify_sub_worktree(
        &self,
        repo_root: &Path,
        sub_worktree_dir: &Path,
        sub_branch: &str,
        base_branch: &str,
    ) -> SubWorktreeState;

    /// Remove a sub-worktree a failed launch left behind, and its branch.
    fn reap_orphan_sub_worktree(&self, repo_root: &Path, sub_worktree_dir: &Path, sub_branch: &str);

    /// Check a secondary repository out, detached at `sha`, under `dest_dir`.
    fn create_secondary_snapshot(
        &self,
        secondary_repo: &Path,
        dest_dir: &Path,
        sha: &str,
    ) -> anyhow::Result<()>;

    /// Remove a secondary snapshot and its registration in the secondary.
    fn remove_secondary_snapshot(&self, secondary_repo: &Path, snapshot_dir: &Path);

    /// The secondary repository a snapshot belongs to.
    fn snapshot_owning_secondary(&self, snapshot_dir: &Path) -> Option<PathBuf>;

    /// The provisioning plan of `scoped` read at `git_ref`.
    fn resolve_provisioning(
        &self,
        repository: &Path,
        scoped: &[ScopedRules],
        git_ref: &str,
    ) -> anyhow::Result<ProvisioningPlan>;

    /// Provision what `plan` names and `worktree` lacks.
    fn provision_missing(
        &self,
        repository: &Path,
        worktree: &Path,
        plan: &ProvisioningPlan,
    ) -> anyhow::Result<()>;

    /// Provision an isolated node's sub-worktree.
    fn provision_node_worktree(
        &self,
        repository: &Path,
        worktree: &Path,
        inherited: &[ScopedRules],
        node_rules: &ProvisioningRules,
        git_ref: &str,
    ) -> anyhow::Result<ProvisioningPlan>;

    /// Have `files` (relative to the Run's worktree, where the daemon just
    /// wrote them) in the worktree the Run's sessions work in: `Ok` once every
    /// one is there. Nothing to do for a Runner that shares the daemon's disk.
    /// A file over [`MAX_SHIPPED_BYTES`](crate::domain::seed_batches::MAX_SHIPPED_BYTES)
    /// does not reach a provided Runner: the caller refuses it first.
    fn send_files(&self, run_id: &str, files: &[PathBuf]) -> anyhow::Result<()>;

    /// Deliver a Tentative's work onto the Run's branch, under the Runner's
    /// merge lock, and emit its Fin de nœud (outcome `completed`): reliable,
    /// kept until the decision side acknowledges it.
    fn deliver_node(&self, request: DeliverRequest) -> BoxFuture<'_, anyhow::Result<Sequenced>>;

    /// Remove a Run's worktrees (under its run dir `run_dir`, wherever the
    /// Racine des Runs put it) and branches (`pdo/run-<id>`, `pdo/sub-<id>*`)
    /// from its repository. Best-effort.
    fn remove_run_workspace(&self, repo_root: &Path, run_dir: &Path, run_id: &str);

    /// Remove the Dossier privé of a Run the embedded Runner carried at some
    /// point: done when there is none, `Err` when something of it is left. A
    /// provided Runner removes its own, told it is entrusted the Run no more.
    fn remove_private_dir(&self, _run_id: &str) -> anyhow::Result<()> {
        Ok(())
    }

    /// The Dossier privé of a Run still on the daemon's disk, if any.
    fn private_dir_left(&self, _run_id: &str) -> Option<PathBuf> {
        None
    }
}
