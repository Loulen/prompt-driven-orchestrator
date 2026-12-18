//! The teardown of ONE Run: its sessions killed, its sandbox merged back and
//! purged, its outputs preserved to the durable store (ADR-0020), its
//! worktrees, branches, secondary snapshots and run directory removed, then
//! `RunArchived` appended.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use tracing::{error, info, warn};

use crate::application::create_run::repos::secondary_repos_dir;
use crate::application::events::append_event;
use crate::application::paths::{durable_run_dir, effective_repo_root, run_dir, run_worktree};
use crate::domain::event::{Event, EventKind};
use crate::domain::merge_state::ARCHIVED_HEADS;
use crate::domain::run_refs::tip_branch;
use crate::domain::state::RunState;
use crate::Runs;
use pdo_workspace::domain::worktree_layout::secondary_snapshot_in;

/// Tear ONE run down and mark it `Archived`: kill its tmux sessions, merge and
/// purge its sandbox, preserve its outputs to the durable store, remove its
/// worktrees, branches, secondary snapshots and run dir, then append
/// `RunArchived`. No cascade and no status precondition here — the caller
/// ([`super::cleanup_run`]) holds the page-mount lock and has already decided this
/// run must go.
pub async fn archive_single_run(state: &Runs, run_state: &RunState) -> Result<(), Box<Response>> {
    let run_id = run_state.run_id.as_str();

    if let Err(error) = state.pages.release(run_id).await {
        error!("cleanup_run: failed to remove page mounts for run {run_id}: {error}");
        return Err(Box::new(
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": "page mount cleanup failed" })),
            )
                .into_response(),
        ));
    }

    let runner = state.runner();
    for node in run_state.nodes.values() {
        let session_name =
            pdo_session::domain::names::node_session_name(run_id, &node.node_id, node.iter);
        runner.kill_session(&session_name);
    }
    let mgr_session = pdo_session::domain::names::manager_session_name(run_id);
    runner.kill_session(&mgr_session);
    // Its Tentatives never come back: both ends of the link forget them.
    state.runner_link().forget_run(run_id);
    // Kill any ad-hoc run shell before the worktree is torn down.
    let shell_session = pdo_session::domain::names::shell_session_name(run_id);
    runner.kill_session(&shell_session);
    // ADR-0136: what its agents left running (a detached server, a watcher)
    // stops before its workspace goes; a provided Runner is told it is
    // entrusted the Run no more.
    crate::application::end_of_run::tidy_on_archive(state, run_id, run_dir(state, run_state)).await;

    // Merge the transcripts back, then destroy the container and purge its staging,
    // all BEFORE any `git worktree remove` below: the container bind-mounts the repo,
    // so removing a live worktree under it hits a busy mount. The tmux sessions were
    // killed just above, so the staging is quiescent. `cleanup` merges FIRST —
    // harvest before purge — capturing post-terminal growth the detached terminal
    // merge missed; idempotent, so the double-merge is safe.
    if !run_state.sandbox.is_off() {
        runner.cleanup_sandbox(run_id);
    }

    // CORE-383: the run dir the Run froze, wherever the Racine des Runs put it
    // (every Run created before the setting reads its default one).
    let run_dir = run_dir(state, run_state);
    let shared_tree = run_worktree(state, run_state);

    // Copy the run's outputs to the durable store BEFORE any worktree is destroyed,
    // so an archived run stays inspectable (ADR-0020). Ordering is load-bearing:
    // `git worktree remove` wipes `worktree/.pdo/artifacts` well before the
    // `remove_dir_all(&run_dir)` at the end.
    preserve_run_outputs_on_archive(&run_dir, &shared_tree, run_id);

    if run_state.place.no_repo {
        // A Run sans dépôt has no git to take back: no worktree, branch,
        // exclusion nor snapshot. Its folder goes, its outputs preserved.
        remove_run_dir(&run_dir, run_id);
        return append_archived(state, run_id, serde_json::Map::new()).await;
    }
    let repo_root = effective_repo_root(state, run_state);

    // The heads the Run has in each repository, read BEFORE the Runner removes
    // its workspace (a provided Runner forgets the Run) and before its branch
    // and its snapshots go: `RunArchived` keeps them, so its État de fusion
    // stays readable once they are cleaned.
    let heads = heads_before_teardown(runner, &repo_root, &run_dir, run_state);

    // Its worktrees — the sub-worktrees (nodes/) before the main one.
    runner.remove_run_workspace(&repo_root, &run_dir, run_id);

    // #672 / ADR-0062: take back the per-skill exclusions this Run wrote in the target
    // repo's `info/exclude` (its `# pdo <run-id>` marked lines only — every other
    // line, PDO's for another Run or the user's, stays intact).
    if let Err(e) = state.skills.withdraw(&repo_root, run_id) {
        warn!("cleanup_run: cannot remove skill exclusions for run {run_id}: {e:#}");
    }

    // Tear down every secondary snapshot BEFORE `remove_dir_all`, and from inside the
    // SECONDARY repo: the `--detach` registration lives in the secondary's `.git`,
    // OUTSIDE `repo_root`, so `remove_dir_all(run_dir)` cannot clear it. Without the
    // per-secondary `prune`, every multi-repo Run leaks a dangling registration and a
    // future `worktree add` at the same path fails 255.
    //
    // DISK-DRIVEN, not projection-driven: the scan must cover snapshots the projection
    // no longer lists — a secondary removed mid-run keeps its snapshot until now, and
    // an orphan snapshot whose event never landed has no pin at all. Iterating
    // `target_repos` would skip and leak both.
    let repos_dir = secondary_repos_dir(&run_dir);
    for entry in std::fs::read_dir(&repos_dir)
        .into_iter()
        .flatten()
        .flatten()
    {
        let snapshot_dir = entry.path();
        if !snapshot_dir.is_dir() {
            continue;
        }
        match runner.snapshot_owning_secondary(&snapshot_dir) {
            Some(secondary) => runner.remove_secondary_snapshot(&secondary, &snapshot_dir),
            None => {
                warn!(
                    "cleanup_run: cannot resolve the owning secondary repo of snapshot {} \
                     (its git pointer is unreadable); removing the directory but leaving any \
                     dangling registration for `git worktree prune` in the secondary",
                    snapshot_dir.display()
                );
                let _ = std::fs::remove_dir_all(&snapshot_dir);
            }
        }
    }

    remove_run_dir(&run_dir, run_id);
    if run_state.place.run_dir.is_some() {
        // CORE-383: a Run on a repository under the Racine des Runs lives in
        // `<root>/<repository>/<id>/`; its repository's folder goes with its last Run.
        prune_empty_parent(&run_dir);
    }
    append_archived(state, run_id, heads).await
}

/// Remove the folder holding `run_dir` if nothing else is left in it.
/// `remove_dir` refuses a non-empty folder: another Run's folder stays.
fn prune_empty_parent(run_dir: &std::path::Path) {
    if let Some(parent) = run_dir.parent() {
        let _ = std::fs::remove_dir(parent);
    }
}

/// Remove the run dir. When it IS the durable store (a Run sans dépôt with no
/// Racine des Runs lives in `~/.pdo/runs/<id>/`), only what the store does not
/// keep goes: its `work/` and its other folders, never the outputs just
/// preserved there.
fn remove_run_dir(run_dir: &std::path::Path, run_id: &str) {
    if !run_dir.exists() {
        return;
    }
    let is_durable = durable_run_dir(run_id).is_some_and(|durable| durable == run_dir);
    if !is_durable {
        if let Err(e) = std::fs::remove_dir_all(run_dir) {
            warn!("failed to remove run dir {}: {e}", run_dir.display());
        }
        return;
    }
    for entry in std::fs::read_dir(run_dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        if DURABLE_ENTRIES.iter().any(|kept| name == *kept) {
            continue;
        }
        let path = entry.path();
        let removed = if path.is_dir() {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
        if let Err(e) = removed {
            warn!("failed to remove {}: {e}", path.display());
        }
    }
}

/// What the durable store keeps of a Run (ADR-0020).
const DURABLE_ENTRIES: [&str; 3] = ["artifacts", "pipeline.yaml", "pipeline.prompts"];

/// Append the Run's `RunArchived`, its teardown done, with the `heads` it had
/// in each repository (none: no payload).
async fn append_archived(
    state: &Runs,
    run_id: &str,
    heads: serde_json::Map<String, serde_json::Value>,
) -> Result<(), Box<Response>> {
    let archived_event = Event {
        id: None,
        run_id: run_id.to_string(),
        ts: pdo_kernel::clock::now_iso(),
        kind: EventKind::RunArchived,
        node_id: None,
        iter: None,
        payload: (!heads.is_empty()).then(|| {
            serde_json::Value::Object(serde_json::Map::from_iter([(
                ARCHIVED_HEADS.to_string(),
                serde_json::Value::Object(heads),
            )]))
        }),
    };
    if let Err(e) = append_event(state, &archived_event).await {
        error!("failed to append run_archived: {e}");
        return Err(Box::new(
            (StatusCode::INTERNAL_SERVER_ERROR, "event log error").into_response(),
        ));
    }

    info!("Run {run_id} archived (cleanup complete)");
    Ok(())
}

/// The head of `run_state` in its primary repository (its branch) and in each
/// writable secondary (its snapshot in `run_dir`, the frozen one, wherever the
/// Racine des Runs put it), by repository, those that resolve.
pub(crate) fn heads_before_teardown(
    git: &dyn pdo_runner::application::Runner,
    repo_root: &std::path::Path,
    run_dir: &std::path::Path,
    run_state: &RunState,
) -> serde_json::Map<String, serde_json::Value> {
    let run_id = run_state.run_id.as_str();
    let primary = git
        .rev_parse(repo_root, &format!("refs/heads/{}", tip_branch(run_id)))
        .map(|sha| (repo_root.to_string_lossy().into_owned(), sha));
    let secondaries = run_state
        .target_repos
        .iter()
        .filter(|pin| !pin.read_only)
        .filter_map(|pin| {
            let snapshot = secondary_snapshot_in(run_dir, &pin.alias);
            snapshot.is_dir().then_some(())?;
            Some((pin.repo.clone(), git.rev_parse(&snapshot, "HEAD")?))
        });
    primary
        .into_iter()
        .chain(secondaries)
        .map(|(repo, sha)| (repo, serde_json::Value::String(sha)))
        .collect()
}

/// Recursively copy `src` into `dst`. Plain files and subdirectories ONLY — sound
/// because the artifacts tree the callers copy holds `output.md` files plus optional
/// images, with no symlinks or nested `.git`.
pub(crate) fn copy_dir_all(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_all(&from, &to)?;
        } else {
            std::fs::copy(&from, &to)?;
            keep_mtime(&from, &to);
        }
    }
    Ok(())
}

/// Give the copy at `to` the mtime of `from`: an output's mtime is when it was
/// written, and the node panel shows it, archived or not. `std::fs::copy`
/// stamps the copy with the archive instant instead. Best effort: on failure
/// the copy stays, with the copy's own date.
fn keep_mtime(from: &std::path::Path, to: &std::path::Path) {
    let Ok(mtime) = std::fs::metadata(from).and_then(|m| m.modified()) else {
        return;
    };
    // `std::fs::copy` carries a read-only source's permissions over: then a
    // read-only handle, enough on Unix where the owner sets the times.
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(to)
        .or_else(|_| std::fs::File::open(to));
    if let Ok(file) = file {
        let _ = file.set_modified(mtime);
    }
}

/// Preserve a run's durable outputs from the soon-to-be-destroyed repo-local
/// `run_dir` into `~/.pdo/runs/<id>/`, so an archived run stays inspectable
/// (ADR-0020).
///
/// Best-effort throughout: any failure is logged and swallowed, because archival MUST
/// still succeed and append `RunArchived`. Called from `cleanup_run` **before** the
/// worktree is destroyed — copy first, delete after.
pub(crate) fn preserve_run_outputs_on_archive(
    run_dir: &std::path::Path,
    shared_tree: &std::path::Path,
    run_id: &str,
) {
    let Some(durable) = durable_run_dir(run_id) else {
        warn!("#315: $HOME unset — skipping durable output preservation for run {run_id}");
        return;
    };

    // If the run dir IS the durable store (a repo that is $HOME, or a Run sans
    // dépôt without a Racine des Runs, CORE-383), the pipeline already sits
    // where the store keeps it; only the artifacts move up from the tree.
    let same = match (run_dir.canonicalize(), durable.canonicalize()) {
        (Ok(run_dir), Ok(durable)) => run_dir == durable,
        _ => run_dir == durable,
    };

    let src_artifacts = shared_tree.join(".pdo").join("artifacts");
    if same {
        if src_artifacts.is_dir() {
            if let Err(e) = copy_dir_all(&src_artifacts, &durable.join("artifacts")) {
                warn!("#315: failed to preserve artifacts for run {run_id}: {e}");
            }
        }
        return;
    }
    let src_yaml = run_dir.join("pipeline.yaml");
    let src_prompts = run_dir.join("pipeline.prompts");

    // Nothing on disk to preserve. Return WITHOUT creating an empty durable dir, or a
    // no-op archive litters `~/.pdo/runs/` with hollow directories.
    if !src_artifacts.is_dir() && !src_yaml.is_file() && !src_prompts.is_dir() {
        return;
    }

    if let Err(e) = std::fs::create_dir_all(&durable) {
        warn!(
            "#315: failed to create durable dir {}: {e}",
            durable.display()
        );
        return;
    }

    if src_artifacts.is_dir() {
        if let Err(e) = copy_dir_all(&src_artifacts, &durable.join("artifacts")) {
            warn!("#315: failed to preserve artifacts for run {run_id}: {e}");
        }
    }

    if src_yaml.is_file() {
        if let Err(e) = std::fs::copy(&src_yaml, durable.join("pipeline.yaml")) {
            warn!("#315: failed to preserve pipeline.yaml for run {run_id}: {e}");
        }
    }

    if src_prompts.is_dir() {
        if let Err(e) = copy_dir_all(&src_prompts, &durable.join("pipeline.prompts")) {
            warn!("#315: failed to preserve pipeline.prompts for run {run_id}: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    fn age(path: &std::path::Path, by: Duration) -> SystemTime {
        let t = SystemTime::now() - by;
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(t)
            .unwrap();
        t
    }

    fn mtime(path: &std::path::Path) -> SystemTime {
        std::fs::metadata(path).unwrap().modified().unwrap()
    }

    /// CORE-282: archiving keeps when each file was written, nested ones too,
    /// so an archived output shows the same date as before.
    #[test]
    fn copy_dir_all_keeps_the_mtimes() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        std::fs::create_dir_all(src.join("node/iter-1/out")).unwrap();
        let top = src.join("top.md");
        let nested = src.join("node/iter-1/out/output.md");
        std::fs::write(&top, "a").unwrap();
        std::fs::write(&nested, "b").unwrap();
        let top_t = age(&top, Duration::from_secs(3 * 3600));
        let nested_t = age(&nested, Duration::from_secs(600));

        let dst = tmp.path().join("dst");
        copy_dir_all(&src, &dst).unwrap();

        assert_eq!(mtime(&dst.join("top.md")), top_t);
        assert_eq!(mtime(&dst.join("node/iter-1/out/output.md")), nested_t);
    }

    /// CORE-282: a read-only file keeps its mtime too (`std::fs::copy` carries
    /// its permissions over to the copy).
    #[cfg(unix)]
    #[test]
    fn copy_dir_all_keeps_the_mtime_of_a_read_only_file() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        std::fs::create_dir_all(&src).unwrap();
        let file = src.join("ro.md");
        std::fs::write(&file, "a").unwrap();
        let t = age(&file, Duration::from_secs(3600));
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o444)).unwrap();

        let dst = tmp.path().join("dst");
        copy_dir_all(&src, &dst).unwrap();

        assert_eq!(mtime(&dst.join("ro.md")), t);
    }

    /// CORE-282: a file older than its execution's start stays inherited once
    /// archived; the copy's own date used to make it look freshly written.
    #[test]
    fn an_inherited_file_stays_inherited_after_archive() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("output.md"), "old").unwrap();
        age(&src.join("output.md"), Duration::from_secs(3600));
        let started = chrono::Utc::now() - chrono::Duration::minutes(10);

        let dst = tmp.path().join("dst");
        copy_dir_all(&src, &dst).unwrap();

        assert!(crate::application::node::io::predates(
            &dst.join("output.md"),
            started
        ));
    }
}
