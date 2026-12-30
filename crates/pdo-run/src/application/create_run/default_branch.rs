//! The branche source at the create boundary (ADR-0117, amending ADR-0070): a
//! gesture that names no branch for a repository is cut from the branch the
//! repository fixes in the Projet of the Run (its tracking ref first), else
//! from the default branch of its remote (`origin/HEAD`), **after a fetch**;
//! without a remote, from the local HEAD's branch, the Run carrying why.
//!
//! Applies to the primary and to each secondary of a gesture (`POST /runs`,
//! `pdo run create`, New Run). A branch the request names is cut as it is,
//! without a fetch (ADR-0070 §3), unless it is a tracking ref of a repository
//! with several remotes: each remote is then read with its own credentials,
//! and the one the branch comes from must answer, or the Run is refused. A
//! Trigger does the same in its own pre-cut fetch, and a Run created from a
//! node session keeps its fetch-free cut (ADR-0070, *Conséquences*): neither
//! passes here.

use pdo_extension_api::AssignmentRefusal;
use pdo_kernel::Actor;
use pdo_workspace::domain::branches::{FetchError, FetchErrorKind};
use pdo_workspace::domain::default_source::{DefaultSource, DefaultSourceKind};
use pdo_workspace::domain::project::Project;
use pdo_workspace::domain::remote_reads::{CutOutcome, CutReads, NeededRemoteUnread};
use tracing::{info, warn};

use super::project::named_project;
use super::request::CreateRunRequest;
use super::target::Refusal;
use crate::application::run_queue::{refusal_answer, GIT_CREDENTIALS_REFUSED};
use crate::Runs;

/// The `refusal.code` of a Run whose branch comes from a remote that did not
/// answer, for any other reason than its credentials.
const REMOTE_NOT_READ: &str = "remote_not_read";

/// A field that is not blank, trimmed.
fn named(field: Option<&str>) -> Option<&str> {
    field.map(str::trim).filter(|s| !s.is_empty())
}

/// The branch the request names for the primary: `source_branch`, else
/// `target_repos[0].base_branch`.
fn primary_branch(req: &CreateRunRequest) -> Option<&str> {
    named(req.source_branch.as_deref()).or_else(|| {
        let first = req.target_repos.first()?;
        named(first.base_branch.as_deref())
    })
}

/// The refusal of a remote the cut needs, as `unread` names it: the code and
/// the text a `409` and a Trigger's fire both say.
pub fn needed_remote_refusal(unread: &NeededRemoteUnread) -> AssignmentRefusal {
    let code = match unread.kind {
        FetchErrorKind::Auth => GIT_CREDENTIALS_REFUSED,
        _ => REMOTE_NOT_READ,
    };
    AssignmentRefusal::new(code, &unread.reason).with_remedy(&unread.remedy)
}

/// The branch a default is cut from, as the Run records it: the default's
/// ref; without a remote (`error` is `no_remote`), the local HEAD's branch
/// (`main`), so the Run still names where it started. A repository whose
/// remote names no default branch, or a detached HEAD, names none: the cut
/// reads HEAD, as before.
fn cut_branch(source: DefaultSource, error: Option<&FetchError>) -> Option<String> {
    if source.kind != DefaultSourceKind::LocalHead {
        return Some(source.name);
    }
    let no_remote = error.is_some_and(|e| e.kind == FetchErrorKind::NoRemote);
    (no_remote && source.name != "HEAD").then_some(source.name)
}

/// A repository of the request, as its cut is prepared.
struct Wanted {
    /// Its place in `target_repos`; `None` for the primary.
    secondary: Option<usize>,
    path: String,
    /// The branch the request names for it.
    branch: Option<String>,
}

/// The repositories `req` names, the primary first.
fn wanted(req: &CreateRunRequest) -> Vec<Wanted> {
    let primary = named(req.target_repo.as_deref())
        .or_else(|| named(req.target_repos.first().map(|r| r.repo.as_str())))
        .map(|path| Wanted {
            secondary: None,
            path: path.to_string(),
            branch: primary_branch(req).map(str::to_string),
        });
    let secondaries = req.target_repos.iter().enumerate().skip(1);
    primary
        .into_iter()
        .chain(secondaries.map(|(index, repo)| Wanted {
            secondary: Some(index),
            path: repo.repo.trim().to_string(),
            branch: named(repo.base_branch.as_deref()).map(str::to_string),
        }))
        .collect()
}

impl Runs {
    /// Read the remotes the cuts of `req` need, every repository side by side,
    /// and write into it the default branche source of each one that names
    /// none. The primary's fetch failure (no remote included) and its remotes
    /// that were not read are frozen into the Run, which then says them; a
    /// secondary's are logged. A path that is not a repository is left alone:
    /// the create refuses it next, naming it.
    ///
    /// `Err` when a repository with several remotes could not read the one its
    /// branch comes from: the Run is refused, naming it.
    pub(super) async fn prepare_source_branches(
        &self,
        actor: &Actor,
        req: &mut CreateRunRequest,
        from_session: bool,
    ) -> Result<(), Refusal> {
        if from_session || req.no_repo {
            return Ok(());
        }
        let project_id = named_project(req).map(str::to_string);
        let project = match project_id.as_deref() {
            Some(id) => self.projects.project(id).await.ok().flatten(),
            None => None,
        };
        let id = project_id.as_deref();
        let wanted = wanted(req);
        let reads = futures_util::future::join_all(
            wanted
                .iter()
                .map(|repo| self.read_before_cut(actor, repo, project.as_ref(), id)),
        )
        .await;
        for (repo, (source, cut)) in wanted.iter().zip(reads) {
            let reads = match cut {
                None => continue,
                Some(Ok(reads)) => reads,
                Some(Err(unread)) => {
                    info!("run create: {} refused: {}", repo.path, unread.reason);
                    return Err(refusal_answer(&needed_remote_refusal(&unread)));
                }
            };
            let branch = source.and_then(|source| cut_branch(source, reads.error.as_ref()));
            match repo.secondary {
                None => {
                    if repo.branch.is_none() {
                        req.source_branch = branch;
                    }
                    req.source_fetch_error = reads.error;
                    req.unread_remotes = reads.unread;
                }
                Some(index) => {
                    warn_of_secondary(&repo.path, &reads);
                    if let Some(branch) = branch {
                        req.target_repos[index].base_branch = Some(branch);
                    }
                }
            }
        }
        Ok(())
    }

    /// Whether `repo` may be cut from its branch, and that branch when the
    /// request names none (the workspace context's git, CORE-387). No outcome
    /// when nothing was read: `repo` is no repository, or its named branch is
    /// cut as it is.
    async fn read_before_cut(
        &self,
        actor: &Actor,
        repo: &Wanted,
        project: Option<&Project>,
        project_id: Option<&str>,
    ) -> (Option<DefaultSource>, Option<CutOutcome>) {
        if let Some(branch) = &repo.branch {
            let read = self
                .projects
                .named_source_after_fetch(actor, &repo.path, branch, project_id);
            return (None, read.await);
        }
        let fixed = project.and_then(|p| p.source_branch_of(&repo.path));
        let read = self
            .projects
            .default_source_after_fetch(actor, &repo.path, fixed, project_id);
        read.await.unzip()
    }
}

/// Log what was not read of a secondary repository, which has no place of its
/// own to say it in the Run.
fn warn_of_secondary(path: &str, reads: &CutReads) {
    let error = reads.error.as_ref();
    if let Some(error) = error.filter(|e| e.kind != FetchErrorKind::NoRemote) {
        warn!(
            "run create: pre-cut fetch of secondary repo {path} failed: {}",
            error.message
        );
    }
    for remote in &reads.unread {
        warn!(
            "run create: remote `{}` of secondary repo {path} was not read: {}",
            remote.remote, remote.message
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(name: &str, kind: DefaultSourceKind) -> DefaultSource {
        DefaultSource {
            name: name.into(),
            kind,
            local: None,
            ahead_of_local: None,
            last_commit_at: None,
            last_commit_subject: None,
        }
    }

    fn error(kind: FetchErrorKind) -> FetchError {
        FetchError {
            kind,
            message: String::new(),
        }
    }

    #[test]
    fn a_remote_or_fixed_default_is_cut_by_its_ref() {
        let fixed = source("origin/develop", DefaultSourceKind::Fixed);
        assert_eq!(cut_branch(fixed, None).as_deref(), Some("origin/develop"));
        // A failed fetch still cuts from the ref, as of the last fetch.
        let remote = source("origin/main", DefaultSourceKind::Remote);
        let failed = error(FetchErrorKind::Network);
        assert_eq!(
            cut_branch(remote, Some(&failed)).as_deref(),
            Some("origin/main")
        );
    }

    #[test]
    fn without_a_remote_the_local_head_branch_is_named() {
        let no_remote = error(FetchErrorKind::NoRemote);
        let head = source("main", DefaultSourceKind::LocalHead);
        assert_eq!(cut_branch(head, Some(&no_remote)).as_deref(), Some("main"));
        let detached = source("HEAD", DefaultSourceKind::LocalHead);
        assert_eq!(cut_branch(detached, Some(&no_remote)), None);
    }

    #[test]
    fn a_remote_without_default_branch_cuts_head_naming_none() {
        let head = source("feature/x", DefaultSourceKind::LocalHead);
        assert_eq!(cut_branch(head.clone(), None), None);
        let failed = error(FetchErrorKind::Network);
        assert_eq!(cut_branch(head, Some(&failed)), None);
    }
}
