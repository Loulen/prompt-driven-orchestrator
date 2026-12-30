//! What the daemon knows of each Run on a provided Runner: where it is, who
//! runs it, where its branch goes, its mirror.

use std::path::{Path, PathBuf};

use anyhow::anyhow;
use pdo_kernel::extension_host::GitCredentials;
use pdo_workspace::domain::clone::is_remote_credential_refusal;
use pdo_workspace::domain::remote::remote_host;

use super::RemoteRunner;
use crate::adapters::files;
use crate::application::relay::RunOwner;
use crate::domain::contract::RunPrepared;
use crate::domain::placement::{run_tree_at, without_repository, Placement};

/// What the daemon knows of one Run on the Runner.
#[derive(Debug, Clone, Default)]
pub(super) struct RunOnRunner {
    /// For whom its git operations are made.
    pub(super) owner: RunOwner,
    /// The daemon's repository and the Runner's workspace root, once cloned.
    pub(super) placement: Option<Placement>,
    /// Where the Run's branch is pushed.
    pub(super) url: Option<String>,
    /// How its last clone on the Runner went; `None` before it, and after a
    /// daemon restart.
    pub(super) prepared: Option<RunPrepared>,
    /// Its Secrets confiés are on the Runner, as far as this daemon knows.
    pub(super) secrets_sent: bool,
}

/// The `origin` of the Run's repository `daemon_root`; `None` for a Run
/// without one, whatever repository its folder may be in.
pub(super) fn run_origin(daemon_root: &Path, run_id: &str) -> Option<String> {
    if without_repository(daemon_root, run_id) {
        return None;
    }
    files::push_url(daemon_root)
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

    /// The Run, cloned under `workspace_root`, back in what the daemon knows
    /// (a daemon restart, a lost Runner reached again): what `owner` says
    /// is known again, what it leaves unsaid stays.
    pub(super) fn restore_run(
        &self,
        run_id: &str,
        daemon_root: &Path,
        workspace_root: &Path,
        owner: RunOwner,
    ) {
        let mut state = self.state();
        let run = state.runs.entry(run_id.to_string()).or_default();
        run.placement = Some(Placement::new(daemon_root, workspace_root));
        run.url = run_origin(daemon_root, run_id);
        run.owner.learn(owner);
    }

    pub(super) fn run_owner(&self, run_id: &str) -> RunOwner {
        let state = self.state();
        state
            .runs
            .get(run_id)
            .map(|r| r.owner.clone())
            .unwrap_or_default()
    }

    /// Where a Run's branch is pushed: recorded at its clone, else its
    /// repository's `origin`.
    pub(super) fn run_url(&self, run_id: &str) -> Option<String> {
        let known = self.state().runs.get(run_id).and_then(|r| r.url.clone());
        known.or_else(|| {
            let root = self.placement(run_id).ok()?.daemon_root;
            run_origin(&root, run_id)
        })
    }

    pub(super) fn git_env(&self, run_id: &str, url: &str, clone: bool) -> Vec<(String, String)> {
        self.git_credentials(run_id, url, clone)
            .env
            .into_iter()
            .collect()
    }

    /// The credentials of a git operation on `url` for the Run's creator,
    /// in its Projet (`clone` ones, else those of a push or a fetch).
    pub(super) fn git_credentials(&self, run_id: &str, url: &str, clone: bool) -> GitCredentials {
        self.wiring
            .git
            .credentials(url, &self.run_owner(run_id), clone)
    }

    /// `error`, when git's words in it say the host of `url` refused
    /// `credentials`: the Run's named refusal as its context (CORE-444),
    /// `doing` saying what the creation was doing. Any other failure as it
    /// is.
    pub(super) fn naming_refusal(
        url: &str,
        credentials: &GitCredentials,
        doing: &str,
        error: anyhow::Error,
    ) -> anyhow::Error {
        if !is_remote_credential_refusal(&format!("{error:#}")) {
            return error;
        }
        let refusal = credentials.refused_run(&remote_host(url), doing);
        error.context(refusal)
    }

    /// The mirror of the tree the Run works in, on the daemon.
    pub(super) fn mirror_worktree(&self, run_id: &str) -> anyhow::Result<PathBuf> {
        Ok(run_tree_at(&self.placement(run_id)?.daemon_root, run_id))
    }

    /// Where the mirror keeps the Run's transcripts (the projects root of
    /// `claude`).
    pub(super) fn mirror_transcripts(daemon_root: &Path, run_id: &str) -> PathBuf {
        crate::application::sandboxes::mirror_transcripts_root(daemon_root, run_id)
    }

    /// Move the mirror to the Runner's branch of the Run.
    pub(super) fn follow(&self, run_id: &str) -> anyhow::Result<String> {
        let url = self
            .run_url(run_id)
            .ok_or_else(|| anyhow!("run {run_id} has no remote to follow"))?;
        let env = self.git_env(run_id, &url, false);
        files::follow_branch(
            &self.mirror_worktree(run_id)?,
            &url,
            &format!("pdo/run-{run_id}"),
            &env,
        )
    }
}
