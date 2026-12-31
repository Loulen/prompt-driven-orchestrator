//! Git, for the whole workspace context: the only module of this crate that
//! runs `git`. [`GitCli`] serves the [`Git`] port; the free functions below it
//! serve the contexts that have not moved onto the port yet (the Run), and the
//! adapters of the skill context (the shallow clone of a Source, the index and
//! `info/exclude` of the worktree a skill is delivered into).
//!
//! Tested against real temporary repositories (`tests/git_*.rs`).

pub mod addresses;
pub mod branches;
pub mod clone;
pub mod default_source;
pub mod fast_forward;
pub mod fetch;
pub mod fetch_head;
pub mod integration;
pub mod manifest;
pub mod repository;
pub mod retention;
pub mod revisions;
pub mod scaffold;
pub mod worktrees;

use std::path::{Path, PathBuf};
use std::time::Duration;

use pdo_kernel::extension_host::{GitAddress, GitCredentials};

use crate::application::ports::{BoxFuture, Git, RemoteFetch};
use crate::domain::branches::{BranchList, FetchError};
use crate::domain::clone::CloneFailure;
use crate::domain::default_source::DefaultSource;
use crate::domain::fast_forward::{FastForwardDone, FastForwardRefused};
use crate::domain::remote_reads::Remote;
use crate::domain::scaffold::{ScaffoldFile, ScaffoldOutcome};

/// The [`Git`] port over the `git` executable.
#[derive(Debug, Clone, Copy, Default)]
pub struct GitCli;

impl Git for GitCli {
    fn validate_repository(&self, path: &str) -> Result<PathBuf, String> {
        repository::validate_target_repo(path)
    }

    fn branches(&self, repo: &Path) -> Result<BranchList, String> {
        branches::branch_list(repo)
    }

    fn fetch<'a>(
        &'a self,
        repo: &'a Path,
        remotes: &'a [RemoteFetch],
        within: Duration,
    ) -> BoxFuture<'a, Vec<Option<FetchError>>> {
        Box::pin(fetch::fetch_remotes(repo, remotes, within))
    }

    fn default_source(&self, repo: &Path, fixed: Option<&str>) -> DefaultSource {
        default_source::default_source(repo, fixed)
    }

    fn is_local_branch(&self, repo: &Path, branch: &str) -> bool {
        repository::ref_exists(repo, &format!("refs/heads/{branch}"))
    }

    fn fast_forward(
        &self,
        repo: &Path,
        branch: &str,
    ) -> Result<FastForwardDone, FastForwardRefused> {
        fast_forward::fast_forward_branch(repo, branch)
    }

    fn remotes(&self, repo: &Path) -> Result<Vec<Remote>, String> {
        repository::remotes(repo)
    }

    fn submodules(&self, repo: &Path) -> Vec<GitAddress> {
        addresses::submodule_addresses(repo)
    }

    fn reached(&self, repo: &Path, remote: &str, credentials: &GitCredentials) -> Option<String> {
        addresses::reached_with(repo, remote, false, &credentials.env)
    }

    fn address_of(&self, url: &str) -> GitAddress {
        addresses::address_of(url)
    }

    fn remote_url(&self, repo: &Path) -> Option<String> {
        repository::remote_url(repo)
    }

    fn create_repository(
        &self,
        parent: &str,
        name: &str,
        files: &[ScaffoldFile],
    ) -> Result<ScaffoldOutcome, String> {
        scaffold::create_repo(parent, name, files)
    }

    fn clone_repository<'a>(
        &'a self,
        url: &'a str,
        dest: &'a Path,
        credentials: &'a GitCredentials,
        on_progress: Box<dyn Fn(&str) + Send + Sync + 'a>,
        cancel: tokio::sync::oneshot::Receiver<()>,
    ) -> BoxFuture<'a, Result<(), CloneFailure>> {
        Box::pin(async move {
            clone::clone_full(url, dest, &credentials.env, on_progress.as_ref(), cancel).await
        })
    }

    fn reach<'a>(
        &'a self,
        url: &'a str,
        credentials: &'a GitCredentials,
    ) -> BoxFuture<'a, Result<(), CloneFailure>> {
        Box::pin(clone::ls_remote(url, &credentials.env))
    }
}
