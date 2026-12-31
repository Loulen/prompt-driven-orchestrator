//! The workspaces of a provided Runner: the mirror cut and pushed, the
//! Runner's clone driven over the link.

use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context};
use pdo_kernel::extension_host::GitRefusal;
use pdo_workspace::domain::provisioning::{ProvisioningPlan, ProvisioningRules, ScopedRules};
use pdo_workspace::domain::remote::shown_remote;
use tracing::{info, warn};

use super::RemoteRunner;
use crate::adapters::files;
use crate::application::registry::{refused_by_runner, RunnerRefusedRun};
use crate::application::workspaces::{
    DeliverRequest, EnsuredSubWorktree, SubWorktreeState, Workspaces,
};
use crate::application::BoxFuture;
use crate::domain::contract::wire::{WireEnsured, WireSubWorktreeState};
use crate::domain::contract::{
    FileBlob, PrepareRun, RunPrepared, RunnerEvent, RunnerRequest, Sequenced, WireDeliver,
};
use crate::domain::placement::{run_of_path, Placement};

impl Workspaces for RemoteRunner {
    /// The mirror is cut as for an embedded Run, its branch pushed, and the
    /// Runner clones it.
    fn create_worktree(
        &self,
        repo_root: &Path,
        worktree_dir: &Path,
        branch: &str,
        source_ref: &str,
    ) -> anyhow::Result<()> {
        let run_id = run_of_path(worktree_dir)
            .ok_or_else(|| anyhow!("{} is not a Run's worktree", worktree_dir.display()))?;
        self.wiring
            .local
            .create_worktree(repo_root, worktree_dir, branch, source_ref)?;
        let prepared = (|| {
            let url = files::push_url(repo_root).ok_or_else(|| {
                anyhow!(
                    "{} has no `origin` to push the Run's branch to",
                    repo_root.display()
                )
            })?;
            let push = self.git_credentials(&run_id, &url, false);
            let push_env: Vec<_> = push.env.clone().into_iter().collect();
            files::push_branch(worktree_dir, &url, branch, &push_env)
                .context("push the Run's branch for its Runner")
                .map_err(|e| {
                    let doing = format!("pushing the Run's branch to {}", shown_remote(&url));
                    Self::naming_refusal(&url, &push, &doing, e)
                })?;
            // Pushed: a creation that fails from here deletes it again
            // (`unpush_run`).
            if let Some(run) = self.state().runs.get_mut(&run_id) {
                run.url = Some(url.clone());
            }
            let clone = self.git_credentials(&run_id, &url, true);
            let value = self
                .request(
                    RunnerRequest::PrepareRun(PrepareRun {
                        run_id: run_id.clone(),
                        clone_url: Some(url.clone()),
                        branch: branch.to_string(),
                        fork_sha: self.wiring.local.rev_parse(worktree_dir, "HEAD"),
                        git_env: clone.env.clone().into_iter().collect(),
                        identity: Default::default(),
                        reset_to: None,
                        keep_folder: false,
                    }),
                    self.wiring.timeouts.long,
                )
                // The Runner answered: its clone failed there (CORE-405),
                // its remote maybe refusing the credentials (CORE-444).
                .map_err(|e| {
                    let e = e.context(RunnerRefusedRun {
                        runner: self.name.clone(),
                    });
                    let doing = format!("cloning {}", shown_remote(&url));
                    Self::naming_refusal(&url, &clone, &doing, e)
                })?;
            let prepared: RunPrepared = serde_json::from_value(value)?;
            anyhow::Ok((url, prepared))
        })();
        match prepared {
            Ok((url, prepared)) => {
                info!(
                    "run {run_id}: cloned on Runner `{}` under {}{}",
                    self.name,
                    prepared.workspace_root.display(),
                    prepared.how()
                );
                let mut state = self.state();
                let run = state.runs.entry(run_id).or_default();
                run.placement = Some(Placement::new(repo_root, &prepared.workspace_root));
                run.prepared = Some(prepared);
                run.url = Some(url);
                Ok(())
            }
            Err(e) => {
                // A Run on a provided Runner keeps its run dir in its repository.
                let run_dir =
                    pdo_workspace::domain::worktree_layout::default_run_dir(repo_root, &run_id);
                self.wiring
                    .local
                    .remove_run_workspace(repo_root, &run_dir, &run_id);
                Err(
                    if refused_by_runner(&e) || e.downcast_ref::<GitRefusal>().is_some() {
                        e
                    } else {
                        e.context(format!("the Runner `{}` could not take the Run", self.name))
                    },
                )
            }
        }
    }

    fn ensure_sub_worktree(
        &self,
        repo_root: &Path,
        sub_worktree_dir: &Path,
        sub_branch: &str,
        base_branch: &str,
        previous_base_sha: Option<&str>,
    ) -> anyhow::Result<EnsuredSubWorktree> {
        let p = self.placement_of_path(sub_worktree_dir)?;
        let value = self.request(
            RunnerRequest::EnsureSubWorktree {
                repo: p.to_runner(repo_root),
                dir: p.to_runner(sub_worktree_dir),
                sub_branch: sub_branch.to_string(),
                base_branch: base_branch.to_string(),
                previous_base_sha: previous_base_sha.map(String::from),
            },
            self.wiring.timeouts.long,
        )?;
        let ensured: WireEnsured = serde_json::from_value(value)?;
        // The sub-worktree is the Runner's alone; the mirror keeps an empty
        // folder in its place, where the daemon writes what the launch ships
        // there (its skills, ADR-0062), afresh at every spawn.
        if is_mirror_folder(&p, sub_worktree_dir) {
            let _ = std::fs::remove_dir_all(sub_worktree_dir);
            std::fs::create_dir_all(sub_worktree_dir).with_context(|| {
                format!(
                    "create the mirror's folder of {}",
                    sub_worktree_dir.display()
                )
            })?;
        }
        Ok(ensured.into())
    }

    fn classify_sub_worktree(
        &self,
        repo_root: &Path,
        sub_worktree_dir: &Path,
        sub_branch: &str,
        base_branch: &str,
    ) -> SubWorktreeState {
        let classified = (|| {
            let p = self.placement_of_path(sub_worktree_dir)?;
            let value = self.request(
                RunnerRequest::ClassifySubWorktree {
                    repo: p.to_runner(repo_root),
                    dir: p.to_runner(sub_worktree_dir),
                    sub_branch: sub_branch.to_string(),
                    base_branch: base_branch.to_string(),
                },
                self.wiring.timeouts.command,
            )?;
            anyhow::Ok(serde_json::from_value::<WireSubWorktreeState>(value)?)
        })();
        match classified {
            Ok(state) => state.into(),
            Err(e) => SubWorktreeState::Occupied {
                detail: format!("the Runner `{}` could not classify it: {e:#}", self.name),
            },
        }
    }

    fn reap_orphan_sub_worktree(
        &self,
        repo_root: &Path,
        sub_worktree_dir: &Path,
        sub_branch: &str,
    ) {
        let Ok(p) = self.placement_of_path(sub_worktree_dir) else {
            return;
        };
        if is_mirror_folder(&p, sub_worktree_dir) {
            let _ = std::fs::remove_dir_all(sub_worktree_dir);
        }
        if let Err(e) = self.request(
            RunnerRequest::ReapOrphanSubWorktree {
                repo: p.to_runner(repo_root),
                dir: p.to_runner(sub_worktree_dir),
                sub_branch: sub_branch.to_string(),
            },
            self.wiring.timeouts.command,
        ) {
            warn!(
                "reap of {} on Runner `{}`: {e:#}",
                sub_worktree_dir.display(),
                self.name
            );
        }
    }

    fn create_secondary_snapshot(
        &self,
        secondary_repo: &Path,
        dest_dir: &Path,
        sha: &str,
    ) -> anyhow::Result<()> {
        self.wiring
            .local
            .create_secondary_snapshot(secondary_repo, dest_dir, sha)?;
        let p = self.placement_of_path(dest_dir)?;
        let run = run_of_path(dest_dir).unwrap_or_default();
        let url = files::secondary_url(secondary_repo, sha);
        let clone = self.git_credentials(&run, &url, true);
        self.request(
            RunnerRequest::CreateSecondarySnapshot {
                git_env: clone.env.clone().into_iter().collect(),
                url: url.clone(),
                dest: p.to_runner(dest_dir),
                sha: sha.to_string(),
            },
            self.wiring.timeouts.long,
        )
        // Its remote refusing the credentials is named (CORE-444).
        .map_err(|e| {
            let doing = format!("cloning the secondary repository {}", shown_remote(&url));
            Self::naming_refusal(&url, &clone, &doing, e)
        })?;
        Ok(())
    }

    fn remove_secondary_snapshot(&self, secondary_repo: &Path, snapshot_dir: &Path) {
        self.wiring
            .local
            .remove_secondary_snapshot(secondary_repo, snapshot_dir);
        if let Ok(p) = self.placement_of_path(snapshot_dir) {
            let _ = self.request(
                RunnerRequest::RemoveSecondarySnapshot {
                    dest: p.to_runner(snapshot_dir),
                },
                self.wiring.timeouts.command,
            );
        }
    }

    fn snapshot_owning_secondary(&self, snapshot_dir: &Path) -> Option<PathBuf> {
        self.wiring.local.snapshot_owning_secondary(snapshot_dir)
    }

    fn resolve_provisioning(
        &self,
        repository: &Path,
        scoped: &[ScopedRules],
        git_ref: &str,
    ) -> anyhow::Result<ProvisioningPlan> {
        self.wiring
            .local
            .resolve_provisioning(repository, scoped, git_ref)
    }

    /// Provisioned in the mirror from the daemon's repository, then shipped:
    /// the Runner's clone has none of the files git does not track.
    fn provision_missing(
        &self,
        repository: &Path,
        worktree: &Path,
        plan: &ProvisioningPlan,
    ) -> anyhow::Result<()> {
        self.wiring
            .local
            .provision_missing(repository, worktree, plan)?;
        let run_id = run_of_path(worktree).unwrap_or_default();
        let p = self.placement_of_path(worktree)?;
        let blobs: Vec<FileBlob> = plan
            .entries
            .iter()
            .filter(|e| !e.provided_by_git)
            .flat_map(|e| {
                files::collect_dereferenced(&p.daemon_root, &worktree.join(&e.relative_path))
            })
            .collect();
        self.seed_files(&run_id, blobs, None, self.wiring.timeouts.long)
    }

    fn send_files(&self, run_id: &str, files: &[PathBuf]) -> anyhow::Result<()> {
        self.send_mirrored(run_id, files)
    }

    /// On the Runner, from its copy of the Run's worktree: the files the
    /// daemon provisioned there are its source.
    fn provision_node_worktree(
        &self,
        _repository: &Path,
        worktree: &Path,
        inherited: &[ScopedRules],
        node_rules: &ProvisioningRules,
        git_ref: &str,
    ) -> anyhow::Result<ProvisioningPlan> {
        let run = run_of_path(worktree)
            .ok_or_else(|| anyhow!("{} is not a path of a Run", worktree.display()))?;
        let p = self.placement(&run)?;
        let run_worktree = crate::domain::placement::run_tree_at(&p.daemon_root, &run);
        let value = self.request(
            RunnerRequest::ProvisionNodeWorktree {
                repo: p.to_runner(&run_worktree),
                worktree: p.to_runner(worktree),
                inherited: inherited.to_vec(),
                node_rules: node_rules.clone(),
                git_ref: git_ref.to_string(),
            },
            self.wiring.timeouts.long,
        )?;
        Ok(serde_json::from_value(value)?)
    }

    /// The Runner delivers (commit, merge-back, push) and answers with the
    /// Fin de nœud, its outputs and transcripts; the mirror takes them, then
    /// moves to the pushed branch, before the decision side rules on it.
    fn deliver_node(&self, request: DeliverRequest) -> BoxFuture<'_, anyhow::Result<Sequenced>> {
        Box::pin(async move {
            let p = self.placement(&request.key.run_id)?;
            let wire = WireDeliver {
                key: request.key.clone(),
                run_worktree: p.to_runner(&request.run_worktree),
                node_worktree: p.to_runner(&request.node_worktree),
                isolated: request.isolated,
                sub_branch: request.sub_branch.clone(),
                spawn_base: request.spawn_base.clone(),
                identity: request.identity.clone(),
                session_id: request.session_id.clone(),
                harness: request.harness.clone(),
                names: request.names.clone(),
            };
            let value = self
                .request_async(RunnerRequest::DeliverNode(wire), self.wiring.timeouts.long)
                .await?;
            let sequenced: Sequenced = serde_json::from_value(value)?;
            if let RunnerEvent::NodeEnded(ended) = &sequenced.event {
                let me = self.me.upgrade().ok_or_else(|| anyhow!("runner gone"))?;
                let ended = ended.clone();
                tokio::task::spawn_blocking(move || me.mirror_node_end(&request, &ended)).await??;
            }
            Ok(sequenced)
        })
    }

    fn remove_run_workspace(&self, repo_root: &Path, run_dir: &Path, run_id: &str) {
        {
            let mut state = self.state();
            state.transcripts_ended.retain(|key| key.run_id != run_id);
            state.last_delta_taken.retain(|key| key.run_id != run_id);
        }
        self.wiring
            .local
            .remove_run_workspace(repo_root, run_dir, run_id);
        if let Ok(link) = self.link() {
            self.notify(
                &link,
                RunnerRequest::ForgetRun {
                    run_id: run_id.to_string(),
                },
            );
        }
    }
}

/// Whether `dir`, a sub-worktree's place on the daemon's disk, is the
/// mirror's own folder, the daemon's to empty: never a checkout (a `.git`
/// in it), which a Runner rooted where the daemon is, or seeing its disk
/// through a mount, works in.
pub(super) fn is_mirror_folder(p: &Placement, dir: &Path) -> bool {
    p.to_runner(dir) != dir && !dir.join(".git").exists()
}
