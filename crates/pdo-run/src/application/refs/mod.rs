//! A Run's refs (#749, ADR-0067 §1) — its fork point, its tip, each delivery's
//! `before`/`after`, a live node's branch, its working tree — and the full
//! content of one file at one of them, for the Review page.

use std::path::PathBuf;

use axum::extract::Json;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use pdo_runner::application::reads::{is_safe_path, is_safe_ref, GitError, Reads};
use serde::Deserialize;

use crate::application::events::load_projected;
use crate::application::paths::effective_repo_root;
use crate::domain::event::Event;
use crate::domain::run_refs;
use crate::domain::state::{RepoPin, RunState};
use crate::Runs;

pub mod source_drift;

/// The Run's shared worktree, when it still exists on disk (#835). `None` once
/// the Run is finished and cleaned up, or archived: the `worktree` ref is gone.
pub fn run_worktree_dir(state: &Runs, run_state: &RunState) -> Option<PathBuf> {
    let dir = crate::application::paths::run_worktree(state, run_state);
    state.runner().is_git_worktree(&dir).then_some(dir)
}

/// What every surface of a Run sans dépôt says (CORE-383): it exists, it has
/// no branch, refs nor diff — never « run not found ».
pub fn no_repository_message(run_id: &str) -> String {
    format!("run {run_id} has no repository: it worked in a scratch folder, there is no branch, ref or diff to review")
}

/// The refusal of a git read on a Run sans dépôt (CORE-383): it has no branch,
/// no refs, no diff. `None` for any other Run.
pub fn without_repository(run_state: &RunState) -> Option<Response> {
    run_state.place.no_repo.then(|| {
        let message = no_repository_message(&run_state.run_id);
        (
            axum::http::StatusCode::CONFLICT,
            axum::Json(serde_json::json!({
                "error": "run_without_repository",
                "message": message,
            })),
        )
            .into_response()
    })
}

/// A **writable secondary** of a Run, as the Review reads it (CORE-384): its
/// pin, its repository, and its snapshot while it exists on disk.
#[derive(Debug, Clone)]
pub struct ReviewedSecondary {
    pub pin: RepoPin,
    pub repo: PathBuf,
    /// The snapshot (`<run dir>/repos/<alias>/`), `None` once it is gone.
    pub snapshot: Option<PathBuf>,
}

impl ReviewedSecondary {
    /// The snapshot's `HEAD` commit — this repository's « Run tip » — while
    /// the snapshot exists.
    pub fn head(&self, reads: &dyn Reads) -> Option<String> {
        self.snapshot
            .as_deref()
            .and_then(|dir| reads.rev_parse(dir, "HEAD"))
    }
}

/// The Run's secondaries the Review covers: the writable ones, in pin order.
/// A read-only secondary is context, never reviewed (CORE-384).
pub fn reviewed_secondaries(state: &Runs, run_state: &RunState) -> Vec<ReviewedSecondary> {
    run_state
        .target_repos
        .iter()
        .filter(|pin| !pin.read_only)
        .map(|pin| {
            let dir = crate::application::paths::secondary_snapshot(state, run_state, &pin.alias);
            ReviewedSecondary {
                pin: pin.clone(),
                repo: PathBuf::from(&pin.repo),
                snapshot: state.runner().is_git_worktree(&dir).then_some(dir),
            }
        })
        .collect()
}

/// The repository a `?repo=` query names: `None` (absent, empty) is the
/// primary; an alias is a writable secondary, `404` when the Run has no such
/// writable secondary.
pub fn secondary_param(
    state: &Runs,
    run_state: &RunState,
    repo: Option<&str>,
) -> Result<Option<ReviewedSecondary>, Box<Response>> {
    let Some(alias) = repo.map(str::trim).filter(|a| !a.is_empty()) else {
        return Ok(None);
    };
    reviewed_secondaries(state, run_state)
        .into_iter()
        .find(|s| s.pin.alias == alias)
        .map(Some)
        .ok_or_else(|| {
            Box::new(
                (
                    StatusCode::NOT_FOUND,
                    Json(serde_json::json!({
                        "error": format!("unknown repository {alias:?}: not a writable repository of this Run (read-only ones are not reviewed)")
                    })),
                )
                    .into_response(),
            )
        })
}

/// The id a `from`/`to`/`ref` query defaults to when absent: the working tree
/// while it exists (#835), the tip otherwise — the same rule as `run_refs::collect`.
pub fn default_to_id(worktree: Option<&PathBuf>) -> &'static str {
    if worktree.is_some() {
        run_refs::WORKTREE_ID
    } else {
        run_refs::TIP_ID
    }
}

/// What a `from`/`to`/`ref` query value resolved to (#835).
pub enum RefTarget {
    /// A git ref (branch, SHA) to hand to `git`.
    Git(String),
    /// The Run's working tree — read from the worktree dir / its snapshot tree.
    Worktree,
}

#[derive(Deserialize)]
pub struct FileAtRefQuery {
    pub path: String,
    /// Defaults to the Run's working tree while it exists (#835), else to the
    /// Run's tip (`pdo/run-<id>`).
    #[serde(rename = "ref")]
    pub git_ref: Option<String>,
    /// The repository (CORE-384): a writable secondary's alias, absent for
    /// the primary.
    #[serde(default)]
    pub repo: Option<String>,
}

/// `?repo=` of `GET /runs/<id>/refs` (CORE-384).
#[derive(Deserialize, Default)]
pub struct RepoQuery {
    #[serde(default)]
    pub repo: Option<String>,
}

impl Runs {
    /// `GET /runs/<id>/file?path=<repo-relative>&ref=<ref>` (#748): the full content
    /// of one file at one Run ref, for the Review page's context expansion. Text is
    /// served as `text/plain`, anything else as `application/octet-stream`; a path
    /// missing at that ref is a 404.
    pub async fn file_at_ref(&self, run_id: &str, q: FileAtRefQuery) -> Response {
        let state = self;
        let run_id = run_id.to_string();
        let (events, run_state) = match load_projected(state, &run_id).await {
            Ok(t) => t,
            Err(resp) => return *resp,
        };
        if let Some(refusal) = without_repository(&run_state) {
            return refusal;
        }
        if !is_safe_path(&q.path) {
            return (
                StatusCode::BAD_REQUEST,
                format!("invalid path: {:?}", q.path),
            )
                .into_response();
        }
        // CORE-384: a writable secondary reads its own repository and snapshot.
        let secondary = match secondary_param(state, &run_state, q.repo.as_deref()) {
            Ok(s) => s,
            Err(resp) => return *resp,
        };
        // #749: stable Run ref ids resolve like on the structured diff endpoint.
        let (worktree, repo) = match &secondary {
            Some(s) => (s.snapshot.clone(), s.repo.clone()),
            None => (
                run_worktree_dir(state, &run_state),
                effective_repo_root(state, &run_state),
            ),
        };
        let resolved = match &secondary {
            Some(s) => resolve_secondary_param(
                state.runner(),
                s,
                q.git_ref.as_deref(),
                default_to_id(worktree.as_ref()),
            ),
            None => resolve_ref_param(
                &run_id,
                &run_state,
                &events,
                q.git_ref.as_deref(),
                default_to_id(worktree.as_ref()),
            ),
        };
        let target = match resolved {
            Ok(r) => r,
            Err(resp) => return *resp,
        };
        let content = match target {
            RefTarget::Git(git_ref) => state.runner().file_at_ref(&repo, &git_ref, &q.path),
            // #835: the working tree's file is the file on disk (untracked included).
            RefTarget::Worktree => {
                let Some(dir) = worktree else {
                    return (StatusCode::NOT_FOUND, "run worktree not found").into_response();
                };
                match std::fs::read(dir.join(&q.path)) {
                    Ok(bytes) => Ok(bytes),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        return (StatusCode::NOT_FOUND, "file not found at ref").into_response();
                    }
                    Err(e) => {
                        return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response();
                    }
                }
            }
        };
        match content {
            Ok(bytes) => match String::from_utf8(bytes) {
                Ok(text) => (
                    StatusCode::OK,
                    [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
                    text,
                )
                    .into_response(),
                Err(e) => (
                    StatusCode::OK,
                    [(header::CONTENT_TYPE, "application/octet-stream")],
                    e.into_bytes(),
                )
                    .into_response(),
            },
            Err(GitError::Failed { stderr })
                if stderr.contains("does not exist")
                    || stderr.contains("exists on disk, but not in")
                    || stderr.contains("unknown revision")
                    || stderr.contains("not a git repository")
                    || stderr.contains("bad revision")
                    || stderr.contains("nvalid object name") =>
            {
                (StatusCode::NOT_FOUND, "file not found at ref").into_response()
            }
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        }
    }
}

/// Resolve one `from`/`to`/`ref` query value (#749): absent ⇒ `default_id`; a
/// stable Run ref id ⇒ its git ref (404 when the Run knows no such ref) or the
/// working tree (#835); anything else ⇒ a raw git ref, kept for compatibility
/// once it passes the injection guard.
pub fn resolve_ref_param(
    run_id: &str,
    run_state: &RunState,
    events: &[Event],
    value: Option<&str>,
    default_id: &str,
) -> Result<RefTarget, Box<Response>> {
    let value = value.unwrap_or(default_id);
    ref_target(
        value,
        run_refs::resolve_id(run_id, run_state, events, value),
    )
}

/// [`resolve_ref_param`] against a writable secondary (CORE-384).
pub fn resolve_secondary_param(
    reads: &dyn Reads,
    secondary: &ReviewedSecondary,
    value: Option<&str>,
    default_id: &str,
) -> Result<RefTarget, Box<Response>> {
    let value = value.unwrap_or(default_id);
    let head = secondary.head(reads);
    ref_target(
        value,
        run_refs::resolve_secondary_id(&secondary.pin, head.as_deref(), value),
    )
}

fn ref_target(value: &str, resolved: run_refs::Resolved) -> Result<RefTarget, Box<Response>> {
    match resolved {
        run_refs::Resolved::Git(r) => Ok(RefTarget::Git(r)),
        run_refs::Resolved::Worktree => Ok(RefTarget::Worktree),
        run_refs::Resolved::Unknown => Err(Box::new(
            (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": format!("unknown run ref: {value}") })),
            )
                .into_response(),
        )),
        run_refs::Resolved::NotAnId => {
            if !is_safe_ref(value) {
                return Err(Box::new(
                    (StatusCode::BAD_REQUEST, format!("invalid ref: {value:?}")).into_response(),
                ));
            }
            Ok(RefTarget::Git(value.to_string()))
        }
    }
}

impl Runs {
    /// `GET /runs/<id>/refs` (#749, ADR-0067 §1): the Run's refs — fork point, Run
    /// tip, every node delivery's `before`/`after` from the event log (labelled by
    /// node name and `iter`), the live sub-worktree branch of a running isolated
    /// node, and the Run's working tree while it exists (#835, the default
    /// destination) — plus the ready-made delivery pairs. Labels are built here so
    /// the UI and the CLI agree. SHAs are resolved in the Run's effective repository.
    ///
    /// CORE-384: with `repo` (a writable secondary's alias), the refs of that
    /// repository instead (`run_refs::collect_secondary`).
    pub async fn run_refs(&self, run_id: &str, repo: Option<&str>) -> Response {
        let state = self;
        let run_id = run_id.to_string();
        let (events, run_state) = match load_projected(state, &run_id).await {
            Ok(t) => t,
            Err(resp) => return *resp,
        };
        if let Some(refusal) = without_repository(&run_state) {
            return refusal;
        }
        match secondary_param(state, &run_state, repo) {
            Err(resp) => return *resp,
            Ok(Some(secondary)) => {
                let runner = state.runner();
                let sha_of = |r: &str| runner.rev_parse(&secondary.repo, r);
                let head = secondary.head(runner);
                let snapshot = secondary
                    .snapshot
                    .as_deref()
                    .map(|dir| runner.snapshot_worktree(dir).ok());
                return Json(run_refs::collect_secondary(
                    &secondary.pin,
                    &sha_of,
                    head.as_deref(),
                    snapshot.as_ref().map(Option::as_deref),
                ))
                .into_response();
            }
            Ok(None) => {}
        }
        let repo = effective_repo_root(state, &run_state);
        let runner = state.runner();
        let sha_of = |r: &str| runner.rev_parse(&repo, r);
        let snapshot =
            run_worktree_dir(state, &run_state).map(|dir| runner.snapshot_worktree(&dir).ok());
        Json(run_refs::collect(
            &run_id,
            &run_state,
            &events,
            &sha_of,
            snapshot.as_ref().map(Option::as_deref),
        ))
        .into_response()
    }
}
