//! The repository a Review reads (CORE-384): the Run's primary, or one of its
//! writable secondaries — each with its own git store, its own working tree
//! and its own Run refs.

use std::path::Path;

use pdo_run::domain::run_refs::{self, Resolved, RunRefs};
use pdo_workspace::adapters::git::revisions::is_safe_ref;

use super::failure::{Failure, Outcome};
use super::ports::{ReviewedRun, SecondaryRepo};
use super::review::{RefTarget, Review};

/// One reviewed repository of a Run.
pub(crate) struct ReviewedRepo<'a> {
    /// `None` for the primary, the alias of a secondary.
    pub alias: Option<&'a str>,
    /// Where git reads its objects and refs.
    pub path: &'a Path,
    /// Its working tree while it exists (the Run's worktree, a snapshot).
    pub worktree: Option<&'a Path>,
    secondary: Option<&'a SecondaryRepo>,
    /// A secondary's snapshot `HEAD` — its « Run tip ».
    head: Option<String>,
}

/// The alias a `repo` value names: `None` for the primary (absent, empty).
pub(crate) fn alias_of(repo: Option<&str>) -> Option<&str> {
    repo.map(str::trim).filter(|a| !a.is_empty())
}

impl Review {
    /// The repository `repo` names on `run`: the primary when absent, a
    /// writable secondary by its alias — `404` for an unknown alias or a
    /// read-only secondary (never reviewed).
    pub(crate) fn repo<'a>(
        &self,
        run: &'a ReviewedRun,
        repo: Option<&str>,
    ) -> Outcome<ReviewedRepo<'a>> {
        let Some(alias) = alias_of(repo) else {
            return Ok(ReviewedRepo {
                alias: None,
                path: &run.repo,
                worktree: run.worktree.as_deref(),
                secondary: None,
                head: None,
            });
        };
        let secondary = run
            .secondaries
            .iter()
            .find(|s| s.pin.alias == alias)
            .ok_or_else(|| {
                Failure::error(
                    404,
                    format!(
                        "unknown repository {alias:?}: not a writable repository of this Run \
                         (read-only ones are not reviewed)"
                    ),
                )
            })?;
        Ok(ReviewedRepo {
            alias: Some(secondary.pin.alias.as_str()),
            path: &secondary.repo,
            worktree: secondary.snapshot.as_deref(),
            head: secondary
                .snapshot
                .as_deref()
                .and_then(|dir| self.git.rev_parse(dir, "HEAD")),
            secondary: Some(secondary),
        })
    }

    /// The Run refs of `repo`, as `GET /runs/<id>/refs[?repo=]` lists them.
    pub(crate) fn refs_of(
        &self,
        run_id: &str,
        run: &ReviewedRun,
        repo: &ReviewedRepo<'_>,
        snapshot: Option<Option<&str>>,
    ) -> RunRefs {
        let sha_of = |r: &str| self.git.rev_parse_object(repo.path, r);
        match repo.secondary {
            Some(s) => run_refs::collect_secondary(&s.pin, &sha_of, repo.head.as_deref(), snapshot),
            None => run_refs::collect(run_id, &run.state, &run.events, &sha_of, snapshot),
        }
    }
}

impl ReviewedRepo<'_> {
    /// The id a destination defaults to: the working tree while it exists
    /// (#835), the tip otherwise.
    pub fn default_to_id(&self) -> &'static str {
        if self.worktree.is_some() {
            run_refs::WORKTREE_ID
        } else {
            run_refs::TIP_ID
        }
    }

    /// A stable ref id against this repository's refs. Pure: no git call.
    pub fn resolve_id(&self, run_id: &str, run: &ReviewedRun, id: &str) -> Resolved {
        match self.secondary {
            Some(s) => run_refs::resolve_secondary_id(&s.pin, self.head.as_deref(), id),
            None => run_refs::resolve_id(run_id, &run.state, &run.events, id),
        }
    }

    /// Resolve one `from`/`to` value (#749): absent ⇒ `default_id`; a stable
    /// Run ref id ⇒ its git ref (`404` when this repository knows no such ref)
    /// or the working tree (#835); anything else ⇒ a raw git ref, kept for
    /// compatibility once it passes the injection guard (`400` otherwise).
    pub fn resolve_ref(
        &self,
        run_id: &str,
        run: &ReviewedRun,
        value: Option<&str>,
        default_id: &str,
    ) -> Outcome<RefTarget> {
        let value = value.unwrap_or(default_id);
        match self.resolve_id(run_id, run, value) {
            Resolved::Git(r) => Ok(RefTarget::Git(r)),
            Resolved::Worktree => Ok(RefTarget::Worktree),
            Resolved::Unknown => Err(Failure::error(404, format!("unknown run ref: {value}"))),
            Resolved::NotAnId => {
                if !is_safe_ref(value) {
                    return Err(Failure::Text(400, format!("invalid ref: {value:?}")));
                }
                Ok(RefTarget::Git(value.to_string()))
            }
        }
    }
}

/// The last component of a repository's path.
pub(crate) fn folder_name(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(str::to_string)
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}
