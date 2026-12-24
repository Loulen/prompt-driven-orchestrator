//! The **Démontage d'un Run** (CONTEXT.md), archived: what its agents left
//! running stopped, its sandbox merged back
//! and purged, its outputs and its Transcript gardé copied to the durable
//! store (ADR-0020), THEN its Dossier privé, worktrees, branches, secondary
//! snapshots and run directory removed. Idempotent: what is already gone is
//! skipped, so a teardown stopped halfway is resumed whole
//! ([`super::queue`]).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use tracing::{error, info, warn};

use super::kept_transcript::{drop_mirror, keep};
use super::preserve::preserve_run_outputs_on_archive;
use super::removal::{remove_tree, Refusal};
use crate::application::create_run::repos::secondary_repos_dir;
use crate::application::events::{append_event, load_projected};
use crate::application::paths::{effective_repo_root, mirror_dir, run_dir, run_worktree};
use crate::application::run_secrets::fingerprints;
use crate::domain::event::{Event, EventKind};
use crate::domain::state::RunState;
use crate::Runs;

/// Tear `run_state`, archived, down. A teardown that cannot keep or remove
/// everything appends its Archivage incomplet, with the size of what it left
/// (once per cause: a boot that meets the same failure says nothing new, a
/// Retry says it again); one that ends after an Archivage incomplet appends
/// `RunTeardownDone`.
pub(super) async fn tear_down(state: &Arc<Runs>, run_state: &RunState) {
    let run_id = run_state.run_id.as_str();
    let run_dir = run_dir(state, run_state);
    let failure = match Box::pin(take_down(state, run_state)).await {
        Err(cause) => Some((cause, None)),
        Ok(Ended::Kept { left: None }) => {
            forget_fingerprints(state, run_state);
            None
        }
        Ok(Ended::Kept { left: Some(cause) }) => Some((cause, None)),
        Ok(Ended::NotKept { cause, mirror }) => Some((cause, Some(mirror))),
    };
    let incomplete = load_projected(state, run_id)
        .await
        .ok()
        .and_then(|(_, run)| run.archive_incomplete);
    let retried = state.teardowns.take_retried(run_id);
    let event = match failure {
        Some((cause, _)) if !retried && incomplete.as_ref().is_some_and(|i| i.cause == cause) => {
            warn!("run {run_id}: archiving still incomplete: {cause}");
            return;
        }
        Some((cause, mirror)) => {
            warn!("run {run_id}: archiving incomplete: {cause}");
            let private = state.runner().private_dir_left(run_id);
            let mut left = Vec::new();
            if private.is_none() || run_dir.exists() {
                left.push(run_dir.to_string_lossy().into_owned());
            }
            left.extend(private.map(|dir| dir.to_string_lossy().into_owned()));
            if let Some(mirror) = mirror.filter(|mirror| !mirror.starts_with(&run_dir)) {
                left.push(mirror.to_string_lossy().into_owned());
            }
            let measured = left.clone();
            let bytes_left = blocking(move || bytes_in(&measured)).await.ok().flatten();
            let mut payload = serde_json::json!({ "cause": cause, "left_on_disk": left });
            if let Some(bytes) = bytes_left {
                payload["bytes_left"] = bytes.into();
            }
            run_event(run_id, EventKind::RunArchiveIncomplete, Some(payload))
        }
        // A Retry always says how it ended, even on a Run whose Archivage
        // incomplet another teardown already ended.
        None if incomplete.is_some() || retried => {
            run_event(run_id, EventKind::RunTeardownDone, None)
        }
        None => {
            info!("run {run_id}: torn down");
            return;
        }
    };
    if let Err(e) = append_event(state, &event).await {
        error!("run {run_id}: failed to append {:?}: {e}", event.kind);
    }
}

/// Its transcripts are masked and its mirror is gone: what found its Secrets
/// confiés in them goes too.
fn forget_fingerprints(state: &Runs, run_state: &RunState) {
    let run_id = &run_state.run_id;
    let mirror = mirror_dir(&effective_repo_root(state, run_state), run_id);
    if let Some(durable) = state.durable_run_dir(run_id).filter(|_| !mirror.exists()) {
        fingerprints::forget(&durable);
    }
}

/// How many bytes the folders `paths` hold, at least: what cannot be read
/// (the very permission that stopped the teardown) is not counted. `None`
/// when none of them is there to measure.
fn bytes_in(paths: &[String]) -> Option<u64> {
    paths
        .iter()
        .filter_map(|path| crate::application::list::reapable::dir_size_bytes(Path::new(path)))
        .reduce(|a, b| a.saturating_add(b))
}

/// How a teardown that ran every step ended.
enum Ended {
    /// What is kept was kept; `left`: why its folders are still on the disk.
    Kept { left: Option<String> },
    /// Its transcripts could not be kept: its run dir and its `mirror` stay.
    NotKept { cause: String, mirror: PathBuf },
}

fn run_event(run_id: &str, kind: EventKind, payload: Option<serde_json::Value>) -> Event {
    Event {
        id: None,
        run_id: run_id.to_string(),
        ts: pdo_kernel::clock::now_iso(),
        kind,
        node_id: None,
        iter: None,
        payload,
    }
}

/// Every step of the teardown, in order: what is kept is copied before
/// anything is removed. `Err`: a step that stopped it, its folders left.
async fn take_down(state: &Arc<Runs>, run_state: &RunState) -> Result<Ended, String> {
    let run_id = run_state.run_id.as_str();
    // ADR-0136: what its agents left running (a detached server, a watcher)
    // stops before its workspace goes; a provided Runner is told it is
    // entrusted the Run no more.
    crate::application::end_of_run::tidy_on_archive(state, run_id, run_dir(state, run_state)).await;

    let (copying, copied) = (state.clone(), run_state.clone());
    blocking(move || keep_outputs(&copying, &copied)).await?;
    // Its Transcript gardé, from its mirror, before any folder goes: a copy
    // that fails keeps its run dir and its mirror (Archivage incomplet).
    let kept = Box::pin(keep(state, run_state)).await;
    let not_kept = kept
        .as_ref()
        .and_then(|kept| Some((kept.failure.clone()?, kept.mirror.clone())));
    let complete = not_kept.is_none();

    let (removing, removed) = (state.clone(), run_state.clone());
    let left = blocking(move || {
        // Whether or not the rest can go: nothing of it is ever kept, and its
        // sessions and its sandbox, which read it, are gone.
        let private = removing.runner().remove_private_dir(&removed.run_id).err();
        let refused = remove_folders(&removing, &removed, complete);
        if !complete {
            return None;
        }
        if let Some(kept) = &kept {
            drop_mirror(&removing, kept, &removed.run_id);
        }
        let run_dir = run_dir(&removing, &removed);
        let run_dir_left = needs_teardown(&removing, &run_dir, &removed.run_id).then(|| {
            refused.unwrap_or_else(|| format!("{} could not be removed", run_dir.display()))
        });
        private.map(|e| format!("{e:#}")).or(run_dir_left)
    })
    .await?;
    Ok(match not_kept {
        Some((cause, mirror)) => Ended::NotKept { cause, mirror },
        None => Ended::Kept { left },
    })
}

async fn blocking<T: Send + 'static>(
    step: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(step)
        .await
        .map_err(|e| format!("its teardown stopped: {e}"))
}

/// Merge the sandbox's transcripts back and purge it, then copy the Run's
/// outputs to the durable store, BEFORE any worktree is destroyed (ADR-0020).
fn keep_outputs(state: &Runs, run_state: &RunState) {
    // The container bind-mounts the repo: it goes before any `git worktree
    // remove`, its transcripts merged FIRST (harvest before purge),
    // idempotent. Its sessions were stopped by the archive, so its staging
    // is quiescent.
    if !run_state.sandbox.is_off() {
        state.runner().cleanup_sandbox(&run_state.run_id);
    }
    preserve_run_outputs_on_archive(
        &run_dir(state, run_state),
        &run_worktree(state, run_state),
        &run_state.run_id,
        state.durable_run_dir(&run_state.run_id).as_deref(),
    );
}

/// Remove the Run's worktrees, branches, exclusions and secondary snapshots,
/// then, when everything was `complete`ly kept, its run dir. `Some`: why its
/// run dir could not be removed.
fn remove_folders(state: &Runs, run_state: &RunState, complete: bool) -> Option<String> {
    let run_id = run_state.run_id.as_str();
    // CORE-383: the run dir the Run froze, wherever the Racine des Runs put it.
    let run_dir = run_dir(state, run_state);
    if !run_state.place.no_repo {
        remove_git_workspace(
            state,
            &effective_repo_root(state, run_state),
            &run_dir,
            run_id,
        );
    }
    if !complete {
        return None;
    }
    let refused = remove_run_dir(state, &run_dir, run_id);
    if run_state.place.run_dir.is_some() {
        // CORE-383: a Run under the Racine des Runs lives in
        // `<root>/<repository>/<id>/`; its repository's folder goes with its last Run.
        prune_empty_parent(&run_dir);
    }
    refused
}

/// Run `step` alone among the teardowns' git steps in `repo`: they share its
/// `.git` (its `packed-refs`, its worktree registrations). One lock at a time
/// is ever held, so two teardowns never wait on each other's.
fn in_repository<T>(state: &Runs, repo: &Path, step: impl FnOnce() -> T) -> T {
    let lock = state.teardowns.repository(repo);
    let _one_at_a_time = lock.lock().unwrap_or_else(|e| e.into_inner());
    step()
}

/// The git part of a teardown, in `repo_root` and its secondaries.
fn remove_git_workspace(state: &Runs, repo_root: &Path, run_dir: &Path, run_id: &str) {
    let runner = state.runner();
    in_repository(state, repo_root, || {
        // Its worktrees — the sub-worktrees (nodes/) before the main one.
        runner.remove_run_workspace(repo_root, run_dir, run_id);
        // #672 / ADR-0062: take back the per-skill exclusions this Run wrote in
        // the target repo's `info/exclude` (its `# pdo <run-id>` lines only).
        if let Err(e) = state.skills.withdraw(repo_root, run_id) {
            warn!("teardown: cannot remove skill exclusions for run {run_id}: {e:#}");
        }
    });

    // Every secondary snapshot goes BEFORE `remove_dir_all`, from inside the
    // SECONDARY repo: its `--detach` registration lives in the secondary's
    // `.git`, which `remove_dir_all(run_dir)` cannot clear.
    //
    // DISK-DRIVEN, not projection-driven: a secondary removed mid-run keeps
    // its snapshot until now, and an orphan snapshot whose event never landed
    // has no pin at all.
    let repos_dir = secondary_repos_dir(run_dir);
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
            Some(secondary) => in_repository(state, &secondary, || {
                runner.remove_secondary_snapshot(&secondary, &snapshot_dir)
            }),
            None => {
                warn!(
                    "teardown: cannot resolve the owning secondary repo of snapshot {} \
                     (its git pointer is unreadable); removing the directory but leaving any \
                     dangling registration for `git worktree prune` in the secondary",
                    snapshot_dir.display()
                );
                let _ = std::fs::remove_dir_all(&snapshot_dir);
            }
        }
    }
}

/// Whether the folders of `run_id` are still on the disk, its teardown not
/// done: its run dir, or, when it IS the durable store (a Run sans dépôt
/// with no Racine des Runs), anything in it the store does not keep.
pub(super) fn needs_teardown(state: &Runs, run_dir: &Path, run_id: &str) -> bool {
    if !is_durable(state, run_dir, run_id) {
        return run_dir.exists();
    }
    std::fs::read_dir(run_dir)
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| {
            !DURABLE_ENTRIES
                .iter()
                .any(|kept| entry.file_name() == *kept)
        })
}

fn is_durable(state: &Runs, run_dir: &Path, run_id: &str) -> bool {
    state
        .durable_run_dir(run_id)
        .is_some_and(|durable| durable == run_dir)
}

/// Remove the folder holding `run_dir` if nothing else is left in it.
/// `remove_dir` refuses a non-empty folder: another Run's folder stays.
fn prune_empty_parent(run_dir: &Path) {
    if let Some(parent) = run_dir.parent() {
        let _ = std::fs::remove_dir(parent);
    }
}

/// Remove the run dir. When it IS the durable store, only what the store
/// does not keep goes: its `work/` and its other folders, never the outputs
/// just preserved there. `Some`: why it could not, in words.
fn remove_run_dir(state: &Runs, run_dir: &Path, run_id: &str) -> Option<String> {
    if !run_dir.exists() {
        return None;
    }
    if !is_durable(state, run_dir, run_id) {
        let refused = remove_tree(run_dir).err()?;
        warn!("failed to remove run dir {}: {refused}", run_dir.display());
        return Some(format!("Removing the run folder failed: {refused}"));
    }
    let mut refused = None;
    for entry in std::fs::read_dir(run_dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        if DURABLE_ENTRIES.iter().any(|kept| name == *kept) {
            continue;
        }
        let path = entry.path();
        let removed = if path.is_dir() {
            remove_tree(&path)
        } else {
            std::fs::remove_file(&path).map_err(|error| Refusal {
                error,
                folder: run_dir.to_path_buf(),
            })
        };
        if let Err(e) = removed {
            warn!("failed to remove {}: {e}", path.display());
            refused = Some(format!("Removing the run folder failed: {e}"));
        }
    }
    refused
}

/// What the durable store keeps of a Run (ADR-0020).
const DURABLE_ENTRIES: [&str; 5] = [
    "artifacts",
    "pipeline.yaml",
    "pipeline.prompts",
    crate::application::paths::KEPT_TRANSCRIPTS,
    // Until the transcripts are masked and the mirror gone.
    fingerprints::FINGERPRINTS,
];
