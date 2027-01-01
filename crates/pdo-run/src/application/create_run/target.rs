//! What a new Run works in and from: its repository (required at the create
//! boundary, ADR-0033), the branch it is cut from, its frozen secondary pins
//! (ADR-0042), and the pipeline it runs, loaded and checked before anything
//! exists on disk.

use std::path::PathBuf;

use axum::http::StatusCode;
use pdo_pipeline::domain::pipeline::{self, PipelineDef};
use pdo_pipeline::domain::version::PipelineVersionRef;
use tracing::warn;

use super::naming::validate_run_input;
use super::repos::{canonical_or_self, required_target_repo, resolve_secondary_pins};
use super::request::CreateRunRequest;
use crate::application::paths::{effective_repo_root, resolve_pipeline_path};
use crate::application::ports::InstanceDefaults;
use crate::domain::state::{RepoPin, RunState};
use crate::Runs;

/// A refusal of the create path: the status and the JSON body it answers.
pub type Refusal = (StatusCode, serde_json::Value);

pub(super) fn bad_request(message: impl Into<String>) -> Refusal {
    (
        StatusCode::BAD_REQUEST,
        serde_json::json!({ "error": message.into() }),
    )
}

/// The refusal of a Run sans dépôt in no Projet (CORE-383): its Projet
/// carries its Droits.
pub(super) const NO_REPO_WITHOUT_PROJECT: &str =
    "a run without repository is launched in a project: name it (project_id)";

/// A Run sans dépôt (CORE-383) names no repository nor branch: asking for
/// none and naming one is contradictory, refused before any effect.
pub(super) fn no_repository(req: &CreateRunRequest) -> Result<(), Refusal> {
    let names_one = |value: Option<&str>| value.is_some_and(|v| !v.trim().is_empty());
    if names_one(req.target_repo.as_deref())
        || req.target_repos.iter().any(|r| !r.repo.trim().is_empty())
    {
        return Err(bad_request(
            "a run without repository names no repository (target_repo, target_repos)",
        ));
    }
    if names_one(req.source_branch.as_deref()) {
        return Err(bad_request(
            "a run without repository has no branch (source_branch)",
        ));
    }
    Ok(())
}

/// The run dir of a new Run (CONTEXT.md § *Racine des Runs*): under the Racine
/// des Runs read FRESH from `defaults`, else in its repository, else — a Run
/// sans dépôt — under the home's `.pdo/runs/`.
pub(super) fn run_dir(
    state: &Runs,
    defaults: &InstanceDefaults,
    target: Option<&Target>,
    assigned: &crate::application::affectation::Assigned,
    run_id: &str,
) -> Result<PathBuf, Refusal> {
    // A Run on a provided Runner keeps its folder in its repository, or under
    // the home without one: the daemon's mirror of the Runner's workspace
    // lives there (CORE-388). So does a Run that waits for one (API 0.46).
    if !assigned.is_embedded() {
        let root = mirrored_root(state, target, run_id);
        return Ok(pdo_runner::domain::placement::run_dir_at(&root, run_id));
    }
    let home = Some(state.runner().host_home()).filter(|home| !home.as_os_str().is_empty());
    let stored = defaults.runs_root.as_deref();
    let root = pdo_workspace::domain::worktree_layout::runs_root_on_disk(stored, home.as_deref());
    if root.is_none() && stored.is_some_and(|s| !s.trim().is_empty()) {
        tracing::warn!("the runs root {stored:?} needs a home, and the daemon has none: ignored");
    }
    pdo_workspace::domain::worktree_layout::run_dir_for(
        root.as_deref(),
        target.map(|t| t.run_repo_root.as_path()),
        home.as_deref(),
        run_id,
    )
    .ok_or_else(|| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            serde_json::json!({
                "error": "a run without repository needs a runs root or a home: set the runs root"
            }),
        )
    })
}

/// The root of a new Run on the daemon if a provided Runner takes it: its
/// repository, or, for a Run sans dépôt, its run dir under the home's
/// `.pdo/runs/` (the daemon's storage root when it has no home).
pub(super) fn mirrored_root(state: &Runs, target: Option<&Target>, run_id: &str) -> PathBuf {
    if let Some(target) = target {
        return target.run_repo_root.clone();
    }
    let home = state.runner().host_home();
    let storage = match home.as_os_str().is_empty() {
        true => &state.repo_root,
        false => &home,
    };
    pdo_workspace::domain::worktree_layout::default_run_dir(storage, run_id)
}

/// The repositories of a new Run, resolved.
pub(super) struct Target {
    pub run_repo_root: PathBuf,
    /// The primary's base branch as the request named it, if it did.
    pub source_branch: Option<String>,
    /// The ref the Run branch is cut from: the source branch, else `HEAD`.
    pub source_ref: String,
    pub secondary_pins: Vec<RepoPin>,
}

/// Resolve the Run's repositories. `parent` is the projected state of the Run
/// whose node session created this one (ADR-0064).
pub(super) fn resolve(
    state: &Runs,
    req: &CreateRunRequest,
    parent: Option<&RunState>,
) -> Result<Target, Refusal> {
    // The target repo is REQUIRED at the creation boundary (ADR-0033): the daemon's
    // own `repo_root` stays its storage root but is never an implicit Run target, or
    // a Run mutates code in a repository nobody named. The read side keeps its
    // fallback for historical runs (`effective_repo_root`).
    //
    // Normalise the multi-repo shape down to the scalar here, so the ENTIRE
    // downstream primary path (worktree, merge-back, cost) stays unchanged and the
    // array only ever ADDS secondaries.
    //
    // One exception, itself mechanical (ADR-0064): a Run created from a node
    // session defaults to the PARENT's project when the request names none — an
    // orchestrated child is an ordinary run whose common case inherits the
    // orchestrator's repo. An explicit `target_repo`/`target_repos` always wins.
    let effective_target_repo: Option<String> = req
        .target_repo
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            req.target_repos
                .first()
                .map(|r| r.repo.clone())
                .filter(|s| !s.trim().is_empty())
        })
        .or_else(|| {
            // CORE-383: a Run sans dépôt hands no repository down — its run
            // dir is none, and the absence of one is asked, never deduced.
            parent
                .filter(|p| !p.place.no_repo)
                .map(|p| effective_repo_root(state, p).to_string_lossy().into_owned())
        });
    let run_repo_root = required_target_repo(state.runner(), effective_target_repo.as_deref())
        .map_err(bad_request)?;
    primary_first(&run_repo_root, req).map_err(bad_request)?;

    // The primary's base branch is the scalar `source_branch` when present, else
    // `target_repos[0].base_branch`: row 0 of the multi-repo modal carries the
    // primary's branch in the same field the secondaries use.
    let source_branch: Option<String> = req
        .source_branch
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            req.target_repos
                .first()
                .and_then(|r| r.base_branch.clone())
                .filter(|s| !s.trim().is_empty())
        });
    let source_ref = match &source_branch {
        Some(branch) => {
            state
                .runner()
                .validate_source_branch(&run_repo_root, branch)
                .map_err(bad_request)?;
            branch.clone()
        }
        None => "HEAD".to_string(),
    };

    // Resolve the secondary repos into frozen pins (ADR-0042). Each is validated
    // (absolute + git) and its base ref resolved to a single commit NOW — no fetch,
    // so the base is the operator's LOCAL ref. Must resolve BEFORE
    // `append_event`/`create_worktree`, or "a bad repo → no Run" stops holding.
    let secondary_pins = resolve_secondary_pins(state.runner(), &run_repo_root, &req.target_repos)
        .map_err(bad_request)?;

    Ok(Target {
        run_repo_root,
        source_branch,
        source_ref,
        secondary_pins,
    })
}

/// The fork point of the Run `run_id`, frozen NOW from the same local
/// `source_ref` `create_worktree` will cut the run branch from, or a later HEAD
/// move in the shared checkout displaces the LOC/diff base and sweeps in phantom
/// line counts. A resolve failure is non-fatal: it degrades to the
/// `source_branch`/`HEAD` fallback ladder at read time and must never block run
/// creation.
pub(super) fn fork_sha(state: &Runs, target: &Target, run_id: &str) -> Option<String> {
    state
        .runner()
        .rev_parse_verified(&target.run_repo_root, &target.source_ref)
        .inspect_err(|e| {
            let from = &target.source_ref;
            warn!("could not resolve fork_sha for run {run_id} from {from}: {e}");
        })
        .ok()
}

/// `target_repos[0]` is the primary: beside a `target_repo`, it must name the
/// same repository. A list of secondaries alone would lose its first entry
/// without a word, the Run going on with one secondary fewer.
fn primary_first(run_repo_root: &std::path::Path, req: &CreateRunRequest) -> Result<(), String> {
    let Some(first) = req.target_repos.first() else {
        return Ok(());
    };
    let first_repo = first.repo.trim();
    let Some(target_repo) = req.target_repo.as_deref().map(str::trim) else {
        return Ok(());
    };
    // Verbatim first (a URL the create clones), then as the same folder.
    if first_repo.is_empty()
        || target_repo.is_empty()
        || first_repo == target_repo
        || canonical_or_self(std::path::Path::new(first_repo)) == canonical_or_self(run_repo_root)
    {
        return Ok(());
    }
    Err(format!(
        "target_repos[0] is the primary repository: it must be target_repo ({}), got {first_repo}. \
         List the primary first, then the secondaries",
        run_repo_root.display()
    ))
}

/// The pipeline a new Run runs, read from the instance registry.
pub(crate) struct Launchable {
    pub pipeline: PipelineDef,
    /// The template file it was read from, copied into the Run's directory.
    pub pipeline_path: PathBuf,
    /// The version that file is (ADR-0088); `None` outside the registry.
    pub version: Option<PipelineVersionRef>,
    /// The YAML itself, for a pipeline no file holds (a Run de session's).
    pub written: Option<String>,
}

/// The version of the registry pipeline the request names: the last one,
/// the file a Run reads.
pub(super) async fn version_of(state: &Runs, req: &CreateRunRequest) -> Option<PipelineVersionRef> {
    let id = req
        .pipeline_id
        .as_deref()
        .filter(|id| !id.trim().is_empty())
        .unwrap_or(&req.pipeline);
    if id.trim().is_empty() {
        return None;
    }
    state.source_pipelines.last_version(id).await
}

/// Load the pipeline and refuse one a Run cannot run: unreadable or
/// unparsable, a node of a retired type, a collection of several nodes, a
/// dangling edge, an empty script, a cost cap whose `$var` does not resolve to
/// a positive amount, a required prompt missing.
pub(crate) fn load_pipeline(state: &Runs, req: &CreateRunRequest) -> Result<Launchable, Refusal> {
    if let Some(session) = &req.session {
        return super::session::launchable(session);
    }
    let (yaml, pipeline_path) = if let Some(ref pipeline_id) = req.pipeline_id {
        let path = resolve_pipeline_path(&state.repo_root, pipeline_id);
        match std::fs::read_to_string(&path) {
            Ok(yaml) => (yaml, path),
            Err(_) => return Err(bad_request(format!("pipeline not found: {pipeline_id}"))),
        }
    } else {
        let path = resolve_pipeline_path(&state.repo_root, &req.pipeline);
        match std::fs::read_to_string(&path) {
            Ok(y) => (y, path),
            Err(e) => return Err(bad_request(format!("cannot read pipeline: {e}"))),
        }
    };

    let parse_result = pipeline::parse_pipeline(&yaml)
        .map_err(|e| bad_request(format!("pipeline parse error: {e}")))?;
    for diag in &parse_result.diagnostics {
        warn!("pipeline {}: {}", req.pipeline, diag.message);
    }
    let pipeline = parse_result.pipeline;

    // Before the dangling edges: nobody repairs the edge of a node they must
    // remove (ADR-0011).
    let retired = pipeline::retired_node_refusals(&pipeline);
    if !retired.is_empty() {
        return Err(bad_request(retired.join(" ")));
    }

    // Only the first of its nodes would start, and the Run would stall
    // (ADR-0026).
    let collections = pipeline::multi_node_collection_refusals(&pipeline);
    if !collections.is_empty() {
        return Err(bad_request(collections.join(" ")));
    }

    // Dangling edge references are info-only warnings at EDIT time (ADR-0001) but
    // hard refusals at launch: a run started over a dangling port is guaranteed to
    // stall silently mid-run.
    let dangling = pipeline::dangling_edge_references(&pipeline);
    if !dangling.is_empty() {
        return Err(bad_request(format!(
            "cannot launch run: pipeline has dangling edge reference(s): {}",
            dangling.join("; ")
        )));
    }

    // A `script` node runs `bash <body>`, and an empty body exits 0 — a silent
    // no-op masquerading as success. Fail loud at launch, before any run exists.
    let empty_scripts: Vec<String> = pipeline
        .nodes
        .iter()
        .filter(|n| n.node_type == pipeline::NodeType::Script)
        .filter(|n| {
            let path = pipeline::canonical_prompt_path(&pipeline_path, &n.id);
            std::fs::read_to_string(&path)
                .map(|s| s.trim().is_empty())
                .unwrap_or(true)
        })
        .map(|n| n.id.clone())
        .collect();
    if !empty_scripts.is_empty() {
        return Err(bad_request(format!(
            "cannot launch run: script node(s) have an empty body: {}",
            empty_scripts.join(", ")
        )));
    }

    // A `$var` cost cap is resolved against the Run's variables HERE, at
    // launch: a cap that does not resolve to a positive amount would otherwise
    // silently leave the loop uncapped.
    let mut launch_vars = pipeline.variable_defaults();
    launch_vars.extend(req.variables.clone());
    let cap_errors =
        pdo_pipeline::domain::loops::cost_cap_errors_at_launch(&pipeline, &launch_vars);
    if !cap_errors.is_empty() {
        return Err(bad_request(format!(
            "cannot launch run: {}",
            cap_errors.join("; ")
        )));
    }

    validate_run_input(pipeline.prompt_required, &req.input).map_err(bad_request)?;
    Ok(Launchable {
        pipeline,
        pipeline_path,
        version: None,
        written: None,
    })
}
