//! What the daemon knows of each Run on a provided Runner: where it is, who
//! runs it, where its branch goes, its mirror.

use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context};
use pdo_kernel::extension_host::{GitAddress, GitCredentials};
use pdo_workspace::adapters::git::addresses::reached_by_url;
use pdo_workspace::domain::clone::is_remote_credential_refusal;
use pdo_workspace::domain::remote::{remote_host, shown_remote};

use super::RemoteRunner;
use crate::adapters::files::{self, BranchAddress};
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
    pub(super) address: Option<BranchAddress>,
    /// How its last clone on the Runner went; `None` before it, and after a
    /// daemon restart.
    pub(super) prepared: Option<RunPrepared>,
    /// Its Secrets confiés are on the Runner, as far as this daemon knows.
    pub(super) secrets_sent: bool,
}

/// The `origin` of the Run's repository `daemon_root`; `None` for a Run
/// without one, whatever repository its folder may be in.
pub(super) fn run_origin(daemon_root: &Path, run_id: &str) -> Option<BranchAddress> {
    if without_repository(daemon_root, run_id) {
        return None;
    }
    files::push_address(daemon_root)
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
        run.address = run_origin(daemon_root, run_id);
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
    pub(super) fn run_address(&self, run_id: &str) -> Option<BranchAddress> {
        let state = self.state();
        let known = state.runs.get(run_id).and_then(|r| r.address.clone());
        drop(state);
        known.or_else(|| {
            let root = self.placement(run_id).ok()?.daemon_root;
            run_origin(&root, run_id)
        })
    }

    /// What the daemon's own git needs to push to `address` for the Run: the
    /// URL it is given, and its variables.
    pub(super) fn daemon_push(
        &self,
        run_id: &str,
        address: &BranchAddress,
    ) -> (String, Vec<(String, String)>) {
        let credentials = self.push_credentials(run_id, address);
        let url = address.given_with(&credentials).to_string();
        (url, credentials.env.into_iter().collect())
    }

    /// [`Self::daemon_push`], to fetch from `address`.
    pub(super) fn daemon_fetch(
        &self,
        run_id: &str,
        address: &BranchAddress,
    ) -> (String, Vec<(String, String)>) {
        let owner = self.run_owner(run_id);
        let git = &self.wiring.git;
        let credentials = git.credentials(&address.url, &address.fetch, &owner, false);
        let url = address.given_with(&credentials).to_string();
        (url, credentials.env.into_iter().collect())
    }

    /// Push the Run's `branch`, checked out in `worktree`, to `address`; a
    /// remote that refuses the credentials is named.
    pub(super) fn push_run_branch(
        &self,
        run_id: &str,
        worktree: &Path,
        branch: &str,
        address: &BranchAddress,
    ) -> anyhow::Result<()> {
        let credentials = self.push_credentials(run_id, address);
        let env: Vec<_> = credentials.env.clone().into_iter().collect();
        let url = address.given_with(&credentials);
        files::push_branch(worktree, url, branch, &env)
            .context("push the Run's branch for its Runner")
            .map_err(|e| {
                // Where git went, with the variables it was given.
                let reached = reached_by_url(worktree, url, &credentials.env)
                    .map_or_else(|| address.push.reached().to_string(), |by_url| by_url.push);
                let doing = format!("pushing the Run's branch to {}", shown_remote(&reached));
                Self::naming_refusal(&reached, &credentials, &doing, e)
            })
    }

    /// The credentials of a push to `address` for the Run's creator, in its
    /// Projet.
    fn push_credentials(&self, run_id: &str, address: &BranchAddress) -> GitCredentials {
        let owner = self.run_owner(run_id);
        let git = &self.wiring.git;
        git.credentials(&address.url, &address.push, &owner, false)
    }

    /// Those of the clone the Runner makes of `address`, as written.
    pub(super) fn clone_credentials(&self, run_id: &str, address: &GitAddress) -> GitCredentials {
        let owner = self.run_owner(run_id);
        let git = &self.wiring.git;
        git.credentials(&address.written, address, &owner, true)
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
        let address = self
            .run_address(run_id)
            .ok_or_else(|| anyhow!("run {run_id} has no remote to follow"))?;
        let (url, env) = self.daemon_fetch(run_id, &address);
        files::follow_branch(
            &self.mirror_worktree(run_id)?,
            &url,
            &format!("pdo/run-{run_id}"),
            &env,
        )
    }

    /// Reset the mirror of the Run under `daemon_root` to its remote branch.
    pub(super) fn reset_mirror_of(
        &self,
        run_id: &str,
        daemon_root: &Path,
    ) -> anyhow::Result<Option<String>> {
        let Some(address) = run_origin(daemon_root, run_id) else {
            return Ok(None);
        };
        let (url, env) = self.daemon_fetch(run_id, &address);
        let worktree = run_tree_at(daemon_root, run_id);
        let branch = format!("pdo/run-{run_id}");
        files::follow_branch(&worktree, &url, &branch, &env).map(Some)
    }
}
