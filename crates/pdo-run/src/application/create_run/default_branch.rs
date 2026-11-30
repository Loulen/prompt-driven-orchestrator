//! The **branche source par défaut** at the create boundary (ADR
//! draft-la-branche-source-par-defaut-est-distante, amending ADR-0070): a
//! gesture that names no branch for a repository is cut from the branch the
//! repository fixes in the Projet of the Run (its tracking ref first), else
//! from the default branch of its remote (`origin/HEAD`), **after a fetch**;
//! without a remote, from the local HEAD, the Run carrying why.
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
        if from_session {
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
                if source.kind != DefaultSourceKind::LocalHead {
                    req.source_branch = Some(source.name);
                }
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
            if let Some(error) = error.filter(|e| e.kind != FetchErrorKind::NoRemote) {
                warn!(
                    "run create: pre-cut fetch of secondary repo {repo} failed: {}",
                    error.message
                );
            }
            if source.kind != DefaultSourceKind::LocalHead {
                req.target_repos[index].base_branch = Some(source.name);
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
