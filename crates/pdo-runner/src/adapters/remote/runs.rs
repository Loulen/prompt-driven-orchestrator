//! What the daemon knows of each Run on a provided Runner: where it is, who
//! runs it, where its branch goes, its mirror.

use std::path::{Path, PathBuf};

use anyhow::anyhow;
use pdo_extension_api::Actor;

use super::RemoteRunner;
use crate::domain::contract::RunPrepared;
use crate::domain::placement::Placement;

/// What the daemon knows of one Run on the Runner.
#[derive(Debug, Clone, Default)]
pub(super) struct RunOnRunner {
    pub(super) actor: Option<Actor>,
    /// The daemon's repository and the Runner's workspace root, once cloned.
    pub(super) placement: Option<Placement>,
    /// Where the Run's branch is pushed.
    pub(super) url: Option<String>,
    /// How its last clone on the Runner went; `None` before it, and after a
    /// daemon restart.
    pub(super) prepared: Option<RunPrepared>,
}

impl RemoteRunner {
    /// The Run's placement: the daemon's repository and the Runner's root.
    pub(super) fn placement(&self, run_id: &str) -> anyhow::Result<Placement> {
        self.state()
            .runs
            .get(run_id)
            .and_then(|r| r.placement.clone())
            .ok_or_else(|| {
                anyhow!(
                    "run {run_id} has no workspace on the Runner `{}` yet",
                    self.name
                )
            })
    }

    pub(super) fn run_actor(&self, run_id: &str) -> Option<Actor> {
        self.state().runs.get(run_id).and_then(|r| r.actor.clone())
    }

    /// Where a Run's branch is pushed: recorded at its clone, else its
    /// repository's `origin`.
    pub(super) fn run_url(&self, run_id: &str) -> Option<String> {
        let known = self.state().runs.get(run_id).and_then(|r| r.url.clone());
        known.or_else(|| {
            let root = self.placement(run_id).ok()?.daemon_root;
            crate::adapters::files::push_url(&root)
        })
    }

    pub(super) fn git_env(&self, run_id: &str, url: &str, clone: bool) -> Vec<(String, String)> {
        self.wiring
            .git
            .env(url, self.run_actor(run_id).as_ref(), clone)
    }

    /// The mirror of a Run's worktree, on the daemon.
    pub(super) fn mirror_worktree(&self, run_id: &str) -> anyhow::Result<PathBuf> {
        Ok(
            pdo_workspace::domain::worktree_layout::worktree_dir_for_run(
                &self.placement(run_id)?.daemon_root,
                run_id,
            ),
        )
    }

    /// Where the mirror keeps the Run's transcripts (the projects root of
    /// `claude`).
    pub(super) fn mirror_transcripts(daemon_root: &Path, run_id: &str) -> PathBuf {
        daemon_root
            .join(".pdo")
            .join("runs")
            .join(run_id)
            .join("transcripts")
    }

    /// Move the mirror to the Runner's branch of the Run.
    pub(super) fn follow(&self, run_id: &str) -> anyhow::Result<String> {
        let url = self
            .run_url(run_id)
            .ok_or_else(|| anyhow!("run {run_id} has no remote to follow"))?;
        let env = self.git_env(run_id, &url, false);
        crate::adapters::files::follow_branch(
            &self.mirror_worktree(run_id)?,
            &url,
            &format!("pdo/run-{run_id}"),
            &env,
        )
    }
}
