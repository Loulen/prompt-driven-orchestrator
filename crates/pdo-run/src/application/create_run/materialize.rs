//! A new Run on disk: its worktree cut from the source ref, provisioned, its
//! skills delivered, its secondary snapshots, its pipeline copied beside it,
//! its `_input/`, its variables, then its `RunStarted` appended. The append
//! comes last: whatever stops the daemon after it, the Run has all it needs to
//! start (`cut_creation`). Each failure before it takes back what was already
//! made: a refused Run leaves nothing behind, no secret either.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use axum::http::StatusCode;
use pdo_kernel::extension_host::GitRefusal;
use pdo_runner::application::registry::refused_by_runner;
use pdo_runner::application::workspaces::Workspaces;
use pdo_runner::application::Runner;
use pdo_workspace::domain::declared_env::DeclaredVar;
use pdo_workspace::domain::provisioning::ProvisioningPlan;
use pdo_workspace::domain::worktree_layout::{
    default_run_dir, secondary_snapshot_in, work_dir_in, worktree_in,
};
use tracing::{error, warn};

use super::payload::Started;
use super::pipeline_copy::{copy_pipeline_to_run, remove_pipeline_copy};
use super::request::InputFile;
use super::target::{Launchable, Refusal, Target};
use crate::application::events::append_event;
use crate::application::run_pipeline::record_launch_source;
use crate::application::run_queue::git_refused;
use crate::Runs;

/// What the Run is made of on disk.
pub(super) struct Materials<'a> {
    /// Its repositories; `None` for a Run sans dépôt (CORE-383).
    pub target: Option<&'a Target>,
    /// Its own folder, where the Racine des Runs put it (CORE-383).
    pub run_dir: &'a Path,
    pub launchable: &'a Launchable,
    pub provisioning_plan: &'a ProvisioningPlan,
    /// The prompt, written to `_input/output.md`.
    pub input: &'a str,
    pub attachments: &'a [InputFile],
    /// Its own variables, their secrets included.
    pub env: Vec<DeclaredVar>,
}

fn internal(message: String) -> Refusal {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        serde_json::json!({ "error": message }),
    )
}

/// Make the Run exist on disk and in its log. Returns the tree its shared
/// nodes work in: its worktree, or `work/` for a Run sans dépôt.
pub(super) async fn materialize(
    state: &Runs,
    run_id: &str,
    started: &mut Started,
    materials: Materials<'_>,
) -> Result<PathBuf, Refusal> {
    let tree = match materials.target {
        Some(target) => make_worktree(state, run_id, started, target, &materials).await?,
        None => make_work_dir(state, run_id, started, &materials).await?,
    };
    let run_dir = materials.run_dir;
    if materials.target.is_some() && run_dir == default_run_dir(&state.repo_root, run_id) {
        // Run dirs are watched individually and non-recursively, so each new one must
        // be registered. Runs elsewhere (another target repo, the Racine des Runs)
        // stay unwatched — the watcher's run-id detection is rooted at
        // `state.repo_root/.pdo/runs`.
        state.run_dirs.watch(run_dir);
    }
    Ok(tree)
}

/// The last step, once `tree` is made: the Run's own pipeline, its `_input/`
/// and its variables, then its `RunStarted`. On a refusal, takes back what it
/// wrote outside `tree`.
async fn seal(
    state: &Runs,
    run_id: &str,
    started: &Started,
    tree: &Path,
    materials: &Materials<'_>,
) -> Result<(), Refusal> {
    let run_dir = materials.run_dir;
    let launchable = materials.launchable;
    if let Some(yaml) = &launchable.written {
        if let Err(e) = super::session::write_pipeline(run_dir, yaml) {
            error!("failed to write the pipeline of run {run_id}: {e:#}");
        }
    } else if let Err(e) =
        copy_pipeline_to_run(run_dir, &launchable.pipeline_path, &launchable.pipeline)
    {
        error!("failed to copy pipeline to run dir: {e}");
    } else {
        // ADR-0085: remember which shared pipeline the Run came from and what
        // it looked like, so the overwrite warning can say whether it changed.
        record_launch_source(state, run_dir, run_id, &launchable.pipeline_path);
    }
    write_input(tree, materials);

    let env = &materials.env;
    if !env.is_empty() {
        if let Err(e) = state.projects.save_run_env(run_id, env.clone()).await {
            error!("failed to store the variables of run {run_id}: {e}");
            remove_pipeline_copy(run_dir);
            return Err(internal("variables store unavailable".to_string()));
        }
    }
    if let Err(e) = append_event(state, &started.event).await {
        error!("failed to append run_started: {e:#}");
        remove_pipeline_copy(run_dir);
        if !env.is_empty() {
            if let Err(e) = state.projects.save_run_env(run_id, Vec::new()).await {
                error!("the variables of run {run_id}, not created, stay stored: {e}");
            }
        }
        return Err(internal("event log error".to_string()));
    }
    Ok(())
}

/// The prompt and the attachments, in the `_input` artifact of `tree`.
fn write_input(tree: &Path, materials: &Materials<'_>) {
    // Directory-based artifact (ADR-0010).
    let input_dir = tree.join(".pdo").join("artifacts").join("_input");
    if let Err(e) = std::fs::create_dir_all(&input_dir) {
        error!("failed to create _input artifact dir: {e}");
    }
    let input_path = input_dir.join("output.md");
    if let Err(e) = std::fs::write(&input_path, materials.input) {
        error!("failed to write _input/output.md: {e}");
    }
    for attachment in materials.attachments {
        let path = input_dir.join(&attachment.filename);
        if let Err(e) = std::fs::write(&path, &attachment.data) {
            error!("failed to write attachment {}: {e}", attachment.filename);
        }
    }
}

/// A Run on a repository: its worktree cut from the source ref in its run
/// dir, provisioned, its skills, its secondary snapshots, its `RunStarted`.
async fn make_worktree(
    state: &Runs,
    run_id: &str,
    started: &mut Started,
    target: &Target,
    materials: &Materials<'_>,
) -> Result<PathBuf, Refusal> {
    let run_repo_root = &target.run_repo_root;
    let run_dir = materials.run_dir;
    let worktree_dir = worktree_in(run_dir);
    let branch_name = format!("pdo/run-{run_id}");

    // Under the Racine des Runs, the folders above the run dir may not exist yet.
    if let Some(parent) = run_dir.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            error!("failed to create the folder of run {run_id}: {e}");
            return Err(internal(format!(
                "worktree creation failed: cannot create {}: {e}",
                parent.display()
            )));
        }
    }
    // Every call to the Runner below waits for its reply: a provided Runner
    // answers over a link, off the runtime's workers (`on_runner`).
    let runner = state.runner_link().runner();
    let reap = || {
        let (repo, worktree, branch) = (
            run_repo_root.clone(),
            worktree_dir.clone(),
            branch_name.clone(),
        );
        on_runner(runner, move |r| {
            reap_orphan_run_worktree(r, &repo, &worktree, &branch)
        })
    };
    let created = {
        let (repo, worktree, branch, source) = (
            run_repo_root.clone(),
            worktree_dir.clone(),
            branch_name.clone(),
            target.source_ref.clone(),
        );
        on_runner(runner, move |r| {
            r.create_worktree(&repo, &worktree, &branch, &source)
        })
        .await
    };
    if let Err(e) = created {
        error!("failed to create worktree: {e:#}");
        // A remote refused the credentials of its clone or its push: the Run
        // is refused, naming whose (CORE-444).
        if let Some(refusal) = e.downcast_ref::<GitRefusal>() {
            return Err(git_refused(run_id, refusal));
        }
        // A provided Runner that could not clone the Run answered: the
        // daemon did not break, the Runner behind it refused (CORE-405).
        let status = if refused_by_runner(&e) {
            StatusCode::BAD_GATEWAY
        } else {
            StatusCode::INTERNAL_SERVER_ERROR
        };
        return Err((
            status,
            serde_json::json!({ "error": format!("worktree creation failed: {e:#}") }),
        ));
    }

    let provisioned = {
        let (repo, worktree, plan) = (
            run_repo_root.clone(),
            worktree_dir.clone(),
            materials.provisioning_plan.clone(),
        );
        on_runner(runner, move |r| {
            r.provision_missing(&repo, &worktree, &plan)
        })
        .await
    };
    if let Err(e) = provisioned {
        error!("failed to provision the Run's worktree: {e:#}");
        reap().await;
        return Err(internal(format!(
            "Run not created. Provisioning failed: {e:#}. No node was spawned."
        )));
    }

    // #672 / ADR-0062: snapshot the frozen selection's content under the Run dir
    // (outside the worktree), then deliver it into the Run worktree — the tree the
    // non-isolated nodes, the Pipeline Manager and the run shell work in. Paths are
    // excluded per skill in the target repo's `info/exclude` and recorded in the
    // worktree's provisioning manifest, so no skill ever reaches the Run branch. A
    // versioned homonym is skipped and reported on the Run; an I/O failure refuses
    // the Run like a provisioning failure (never a partial environment).
    if let Err(e) = deliver_skills(state, run_id, started, &worktree_dir, run_dir) {
        let _ = state.skills.withdraw(run_repo_root, run_id);
        reap().await;
        return Err(e);
    }

    // Materialise each secondary as a detached, pinned snapshot beside
    // `worktree/`/`nodes/`. At Run start, NOT per-node spawn, so the reap surface
    // stays minimal; in the run dir, so the sandbox sees them at an identical path
    // with the run dir's mount. A failure fails the Run loud before `RunStarted`;
    // otherwise a missing snapshot would silently starve every node reading it.
    let mut created_secondary_snapshots: Vec<(String, PathBuf)> = Vec::new();
    let remove_snapshots = |created: Vec<(String, PathBuf)>| {
        on_runner(runner, move |r| {
            for (repo, snapshot) in &created {
                r.remove_secondary_snapshot(Path::new(repo), snapshot);
            }
        })
    };
    for pin in &target.secondary_pins {
        let dest = secondary_snapshot_in(run_dir, &pin.alias);
        let snapshot = {
            let (repo, dest, sha) = (pin.repo.clone(), dest.clone(), pin.sha.clone());
            on_runner(runner, move |r| {
                r.create_secondary_snapshot(Path::new(&repo), &dest, &sha)
            })
            .await
        };
        if let Err(e) = snapshot {
            error!(
                "failed to create secondary snapshot for {}: {e:#}",
                pin.repo
            );
            remove_snapshots(created_secondary_snapshots).await;
            reap().await;
            if let Some(refusal) = e.downcast_ref::<GitRefusal>() {
                return Err(git_refused(run_id, refusal));
            }
            return Err(internal(format!(
                "secondary snapshot creation failed for {}: {e:#}",
                pin.repo
            )));
        }
        created_secondary_snapshots.push((pin.repo.clone(), dest));
    }

    if let Err(refusal) = seal(state, run_id, started, &worktree_dir, materials).await {
        remove_snapshots(created_secondary_snapshots).await;
        reap().await;
        return Err(refusal);
    }
    Ok(worktree_dir)
}

/// A Run sans dépôt (CORE-383): its `work/` folder, no git, its skills, its
/// `RunStarted`. A failure takes the run dir back.
async fn make_work_dir(
    state: &Runs,
    run_id: &str,
    started: &mut Started,
    materials: &Materials<'_>,
) -> Result<PathBuf, Refusal> {
    let run_dir = materials.run_dir;
    let work_dir = work_dir_in(run_dir);
    if run_dir.exists() {
        // A fresh id never has a folder: one there is someone else's.
        return Err(internal(format!(
            "Run not created: its folder {} already exists",
            run_dir.display()
        )));
    }
    if let Err(e) = std::fs::create_dir_all(&work_dir) {
        error!("failed to create the work folder of run {run_id}: {e}");
        return Err(internal(format!(
            "Run not created: cannot create {}: {e}",
            work_dir.display()
        )));
    }
    let take_back = || {
        let _ = std::fs::remove_dir_all(run_dir);
    };
    if let Err(e) = deliver_skills(state, run_id, started, &work_dir, run_dir) {
        take_back();
        return Err(e);
    }
    if let Err(refusal) = seal(state, run_id, started, &work_dir, materials).await {
        take_back();
        return Err(refusal);
    }
    Ok(work_dir)
}

/// Deliver the Run's frozen skills into `tree`, reporting the skipped ones on
/// its `RunStarted`.
fn deliver_skills(
    state: &Runs,
    run_id: &str,
    started: &mut Started,
    tree: &Path,
    run_dir: &Path,
) -> Result<(), Refusal> {
    match state.skills.deliver(tree, run_dir, run_id, &started.skills) {
        Ok(skipped) => {
            for skipped in &skipped {
                warn!(
                    "run {run_id}: skill '{}' not delivered: {}",
                    skipped.name, skipped.reason
                );
            }
            if !skipped.is_empty() {
                if let Some(payload) = started.event.payload.as_mut() {
                    payload["skipped_skills"] = serde_json::to_value(&skipped).unwrap_or_default();
                }
            }
            Ok(())
        }
        Err(e) => Err(internal(format!(
            "Run not created. Skill delivery failed: {e:#}. No node was spawned."
        ))),
    }
}

/// Run `work` on the Runner from a blocking thread: a provided Runner waits
/// for its reply on the calling thread, which must not be a worker of the
/// runtime (see `FrameLink::send`). The embedded one costs a thread hop.
async fn on_runner<T: Send + 'static>(
    runner: &Arc<dyn Runner>,
    work: impl FnOnce(&dyn Runner) -> T + Send + 'static,
) -> T {
    let runner = runner.clone();
    match tokio::task::spawn_blocking(move || work(runner.as_ref())).await {
        Ok(done) => done,
        Err(e) => std::panic::resume_unwind(e.into_panic()),
    }
}

/// Reap the worktree of a Run aborted at create, and what it left beside it.
///
/// #672: a Run aborted at create may already have snapshotted skills beside the
/// worktree and excluded their paths in the repo's `info/exclude`; take both back
/// before the (then empty) Run directory goes.
pub fn reap_orphan_run_worktree(
    workspaces: &dyn Workspaces,
    repo_root: &Path,
    worktree_dir: &Path,
    branch: &str,
) {
    workspaces.reap_orphan_sub_worktree(repo_root, worktree_dir, branch);
    // The run dir is the worktree's parent, wherever the Racine des Runs put it.
    let run_dir = worktree_dir.parent();
    if let Some(run_id) = branch.strip_prefix("pdo/run-") {
        let _ = pdo_skill::adapters::delivery::remove_exclusions(repo_root, run_id);
        if let Some(run_dir) = run_dir {
            let _ = std::fs::remove_dir_all(pdo_skill::domain::delivery::snapshot_root(run_dir));
        }
    }
    if let Some(run_dir) = run_dir {
        let _ = std::fs::remove_dir(run_dir);
    }
}
