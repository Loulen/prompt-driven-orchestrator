//! The **branche source par défaut** at the create boundary (ADR
//! draft-la-branche-source-par-defaut-est-distante, amending ADR-0070): a
//! gesture that names no branch for a repository is cut from the branch the
//! repository fixes in the Projet of the Run (its tracking ref first), else
//! from the default branch of its remote (`origin/HEAD`), **after a fetch**;
//! without a remote, from the local HEAD's branch, the Run carrying why.
//!
//! Applies to the primary and to each secondary of a gesture (`POST /runs`,
//! `pdo run create`, New Run). A branch the request names is cut as it is,
//! without a fetch (ADR-0070 §3). A Trigger keeps its own branch and its own
//! pre-cut fetch, and a Run created from a node session keeps its fetch-free
//! cut (ADR-0070, *Conséquences*): neither passes here.

use pdo_kernel::extension_host::GitOperationKind;
use pdo_kernel::Actor;
use pdo_workspace::adapters::git::default_source::default_source;
use pdo_workspace::adapters::git::repository::validate_target_repo;
use pdo_workspace::adapters::git::GitCli;
use pdo_workspace::application::fetch_for;
use pdo_workspace::domain::branches::{FetchError, FetchErrorKind};
use pdo_workspace::domain::default_source::{DefaultSource, DefaultSourceKind};
use pdo_workspace::domain::project::Project;
use tracing::warn;

use super::project::named_project;
use super::request::CreateRunRequest;
use crate::Runs;

/// A field that is not blank, trimmed.
fn named(field: Option<&str>) -> Option<&str> {
    field.map(str::trim).filter(|s| !s.is_empty())
}

/// Whether the request names the primary's branch: `source_branch`, else
/// `target_repos[0].base_branch`.
fn names_primary_branch(req: &CreateRunRequest) -> bool {
    named(req.source_branch.as_deref()).is_some()
        || named(
            req.target_repos
                .first()
                .and_then(|r| r.base_branch.as_deref()),
        )
        .is_some()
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

impl Runs {
    /// Write into `req` the default branche source of each of its
    /// repositories that names none, fetched first. The primary's fetch
    /// failure (no remote included) is frozen into the Run, which then says
    /// it started on local state. A path that is not a repository is left
    /// alone: the create refuses it next, naming it.
    pub(super) async fn apply_default_branches(
        &self,
        actor: &Actor,
        req: &mut CreateRunRequest,
        from_session: bool,
    ) {
        if from_session || req.no_repo {
            return;
        }
        let project_id = named_project(req).map(str::to_string);
        let project = match project_id.as_deref() {
            Some(id) => self.projects.project(id).await.ok().flatten(),
            None => None,
        };
        let primary = named(req.target_repo.as_deref())
            .or_else(|| named(req.target_repos.first().map(|r| r.repo.as_str())))
            .map(str::to_string);
        if let Some(primary) = primary.filter(|_| !names_primary_branch(req)) {
            if let Some((source, error)) = self
                .default_after_fetch(actor, &primary, project.as_ref(), project_id.as_deref())
                .await
            {
                req.source_branch = cut_branch(source, error.as_ref());
                req.source_fetch_error = error;
            }
        }
        for index in 1..req.target_repos.len() {
            let input = &req.target_repos[index];
            if named(input.base_branch.as_deref()).is_some() {
                continue;
            }
            let repo = input.repo.trim().to_string();
            let Some((source, error)) = self
                .default_after_fetch(actor, &repo, project.as_ref(), project_id.as_deref())
                .await
            else {
                continue;
            };
            if let Some(error) = error
                .as_ref()
                .filter(|e| e.kind != FetchErrorKind::NoRemote)
            {
                warn!(
                    "run create: pre-cut fetch of secondary repo {repo} failed: {}",
                    error.message
                );
            }
            if let Some(branch) = cut_branch(source, error.as_ref()) {
                req.target_repos[index].base_branch = Some(branch);
            }
        }
    }

    /// Fetch `path` for `actor`, then read its default branche source.
    /// `None` when `path` is not a repository.
    async fn default_after_fetch(
        &self,
        actor: &Actor,
        path: &str,
        project: Option<&Project>,
        project_id: Option<&str>,
    ) -> Option<(DefaultSource, Option<FetchError>)> {
        let repo = validate_target_repo(path).ok()?;
        let error = fetch_for(
            &GitCli,
            self.extensions(),
            &repo,
            actor,
            GitOperationKind::Fetch,
            project_id,
        )
        .await;
        let fixed = project.and_then(|p| p.source_branch_of(path));
        Some((default_source(&repo, fixed), error))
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
