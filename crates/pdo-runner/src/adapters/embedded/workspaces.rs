//! The embedded Runner's workspaces: git worktrees on the daemon's disk.

use std::path::{Path, PathBuf};

use pdo_workspace::adapters::fs::provisioner;
use pdo_workspace::adapters::git::worktrees;
use pdo_workspace::domain::provisioning::{ProvisioningPlan, ProvisioningRules, ScopedRules};
use tracing::warn;

use super::EmbeddedRunner;
use crate::application::workspaces::{
    DeliverRequest, EnsuredSubWorktree, SubWorktreeState, Workspaces,
};
use crate::application::BoxFuture;
use crate::domain::contract::{Delivery, NodeEnded, NodeOutcome, RunnerEvent, Sequenced};

impl Workspaces for EmbeddedRunner {
    fn create_worktree(
        &self,
        repo_root: &Path,
        worktree_dir: &Path,
        branch: &str,
        source_ref: &str,
    ) -> anyhow::Result<()> {
        worktrees::create_worktree(repo_root, worktree_dir, branch, source_ref)
    }

    fn ensure_sub_worktree(
        &self,
        repo_root: &Path,
        sub_worktree_dir: &Path,
        sub_branch: &str,
        base_branch: &str,
        previous_base_sha: Option<&str>,
    ) -> anyhow::Result<EnsuredSubWorktree> {
        worktrees::ensure_sub_worktree(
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
        worktrees::classify_sub_worktree(repo_root, sub_worktree_dir, sub_branch, base_branch)
    }

    fn reap_orphan_sub_worktree(
        &self,
        repo_root: &Path,
        sub_worktree_dir: &Path,
        sub_branch: &str,
    ) {
        worktrees::reap_orphan_sub_worktree(repo_root, sub_worktree_dir, sub_branch)
    }

    fn create_secondary_snapshot(
        &self,
        secondary_repo: &Path,
        dest_dir: &Path,
        sha: &str,
    ) -> anyhow::Result<()> {
        worktrees::create_secondary_snapshot(secondary_repo, dest_dir, sha)
    }

    fn remove_secondary_snapshot(&self, secondary_repo: &Path, snapshot_dir: &Path) {
        worktrees::remove_secondary_snapshot(secondary_repo, snapshot_dir)
    }

    /// Two roads, git-authoritative first: `git rev-parse --git-common-dir`
    /// in the snapshot returns the secondary's shared `.git`, whose parent is
    /// the repo root; else the `gitdir:` pointer in `<snapshot>/.git`
    /// (`<secondary>/.git/worktrees/<name>`), the root being the path before
    /// `/.git/`. `None` when neither resolves.
    fn snapshot_owning_secondary(&self, snapshot_dir: &Path) -> Option<PathBuf> {
        if let Ok(output) = std::process::Command::new("git")
            .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
            .current_dir(snapshot_dir)
            .output()
        {
            if output.status.success() {
                let common = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if let Some(root) = Path::new(&common).parent() {
                    if !root.as_os_str().is_empty() {
                        return Some(root.to_path_buf());
                    }
                }
            }
        }
        let pointer = std::fs::read_to_string(snapshot_dir.join(".git")).ok()?;
        let raw = pointer.lines().next()?.strip_prefix("gitdir:")?.trim();
        let gitdir = Path::new(raw);
        let idx = gitdir
            .iter()
            .position(|c| c == std::ffi::OsStr::new(".git"))?;
        let root: PathBuf = gitdir.iter().take(idx).collect();
        (!root.as_os_str().is_empty()).then_some(root)
    }

    fn resolve_provisioning(
        &self,
        repository: &Path,
        scoped: &[ScopedRules],
        git_ref: &str,
    ) -> anyhow::Result<ProvisioningPlan> {
        provisioner::resolve_at_git_ref(repository, scoped, git_ref)
    }

    fn provision_missing(
        &self,
        repository: &Path,
        worktree: &Path,
        plan: &ProvisioningPlan,
    ) -> anyhow::Result<()> {
        provisioner::provision_missing(repository, worktree, plan)
    }

    fn provision_node_worktree(
        &self,
        repository: &Path,
        worktree: &Path,
        inherited: &[ScopedRules],
        node_rules: &ProvisioningRules,
        git_ref: &str,
    ) -> anyhow::Result<ProvisioningPlan> {
        provisioner::provision_node_worktree(repository, worktree, inherited, node_rules, git_ref)
    }

    /// The Run's sessions work in the worktree the daemon wrote them in.
    fn send_files(&self, _run_id: &str, _files: &[PathBuf]) -> anyhow::Result<()> {
        Ok(())
    }

    /// The lock guards the *git operation*, not the nodes' work: two
    /// non-isolated Tentatives still run side by side in the shared worktree
    /// (ADR-0060). It only stops two deliveries from racing on the same index.
    fn deliver_node(&self, request: DeliverRequest) -> BoxFuture<'_, anyhow::Result<Sequenced>> {
        Box::pin(async move {
            let outcome = {
                let _lock = self.merge_lock.lock().await;
                worktrees::deliver_node_work(
                    &request.run_worktree,
                    &request.node_worktree,
                    request.isolated,
                    &request.sub_branch,
                    &worktrees::DeliveryLabel::of_node(&request.key.node_id, request.key.iter)
                        .with_names(request.names.clone()),
                    request.spawn_base.as_deref(),
                    &request.identity,
                )?
            };
            let delivery = delivery_of(outcome);
            let commit = match &delivery {
                Delivery::Delivered { after, .. } => Some(after.clone()),
                Delivery::ResolvedInNodeFavour { merge_commit, .. } => Some(merge_commit.clone()),
                Delivery::Conflict { .. } | Delivery::NotDelivered => None,
            };
            Ok(self.record(RunnerEvent::NodeEnded(NodeEnded {
                key: request.key,
                outcome: NodeOutcome::Completed,
                delivery,
                outputs: Vec::new(),
                commit,
                transcript_refs: Vec::new(),
                files: Vec::new(),
                transcripts: Vec::new(),
            })))
        })
    }

    fn remove_run_workspace(&self, repo_root: &Path, run_dir: &Path, run_id: &str) {
        let git = |args: &[&str], dir: Option<&Path>| {
            let mut cmd = std::process::Command::new("git");
            cmd.args(args);
            if let Some(dir) = dir {
                cmd.arg(dir);
            }
            cmd.current_dir(repo_root).output()
        };
        // Sub-worktrees (nodes/) must go before the main worktree.
        let nodes_dir = run_dir.join("nodes");
        for node_entry in std::fs::read_dir(&nodes_dir)
            .into_iter()
            .flatten()
            .flatten()
        {
            for iter_entry in std::fs::read_dir(node_entry.path())
                .into_iter()
                .flatten()
                .flatten()
            {
                let sub_wt = iter_entry.path();
                if sub_wt.is_dir() {
                    let _ = git(&["worktree", "remove", "--force"], Some(&sub_wt));
                }
            }
        }
        let worktree_dir = run_dir.join("worktree");
        if worktree_dir.exists() {
            if let Ok(o) = git(&["worktree", "remove", "--force"], Some(&worktree_dir)) {
                if !o.status.success() {
                    warn!(
                        "git worktree remove failed: {}",
                        String::from_utf8_lossy(&o.stderr)
                    );
                }
            }
        }
        for pattern in [format!("pdo/run-{run_id}"), format!("pdo/sub-{run_id}*")] {
            if let Ok(o) = git(&["branch", "--list", &pattern], None) {
                let branches = String::from_utf8_lossy(&o.stdout);
                for branch in branches.lines() {
                    let branch = branch.trim().trim_start_matches("* ");
                    if !branch.is_empty() {
                        let _ = git(&["branch", "-D", branch], None);
                    }
                }
            }
        }
    }

    fn remove_private_dir(&self, run_id: &str) -> anyhow::Result<()> {
        self.drop_private_dir(run_id)
    }

    fn private_dir_left(&self, run_id: &str) -> Option<PathBuf> {
        self.private_dir_on_disk(run_id)
    }
}

/// The workspace context's outcome, as the contract carries it.
fn delivery_of(outcome: worktrees::DeliveryOutcome) -> Delivery {
    match outcome {
        worktrees::DeliveryOutcome::Delivered(d) => Delivery::Delivered {
            before: d.before,
            after: d.after,
        },
        worktrees::DeliveryOutcome::ResolvedInNodeFavour(a) => Delivery::ResolvedInNodeFavour {
            pipeline_tip: a.pipeline_tip,
            node_tip: a.node_tip,
            merge_commit: a.merge_commit,
            conflicting_files: a.conflicting_files,
        },
        worktrees::DeliveryOutcome::Conflict(c) => Delivery::Conflict {
            detail: c.detail,
            pipeline_tip: c.pipeline_tip,
            node_tip: c.node_tip,
            conflicting_files: c.conflicting_files,
        },
    }
}
