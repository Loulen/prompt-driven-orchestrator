//! How an aborted spawn is recorded: before `NodeStarted` (the orphan reaped,
//! the node interrupted) or after it, its launch failed ([`launch_failed`]: the
//! node interrupted, or the benign loser of a duplicate told apart).

use std::path::PathBuf;

use pdo_runner::application::{LaunchError, RunnerUnreachable};
use pdo_runner::domain::contract::NodeCommand;
use tracing::{error, warn};

use super::warnings::HARNESS_BINARY_MISSING_CODE;
use super::*;
use crate::application::events::{append_event_with, load_events};
use crate::domain::event;
use crate::domain::last_session::kept_answer_lost;
use crate::domain::runner_loss::RUNNER_UNREACHABLE;

/// The code of a spawn that failed on `error`: [`RUNNER_UNREACHABLE`] when the
/// Runner did not answer, for its provider may declare it lost, else
/// `spawn_aborted`.
pub(super) fn code_of(error: &anyhow::Error) -> &'static str {
    if RunnerUnreachable::is_behind(error) {
        RUNNER_UNREACHABLE
    } else {
        "spawn_aborted"
    }
}

/// Interrupt a run when a node spawn aborts *before* `NodeStarted` is appended
/// (#279 / #498, ADR-0050 §1). Reaps any orphaned sub-worktree + branch the
/// spawn created, then appends a visible cause naming the node.
///
/// Since résilience (ADR-0049) the cause is `NodeInterrupted`, **not**
/// `RunFailed`: a spawn abort is an infra incident, not a business failure, so
/// the runtime never terminalises the run. The guard's `validate_interrupt`
/// admits a `NodeInterrupted` even for an iteration that never opened a
/// `NodeStarted` row, so the projection materialises the node `Interrupted` and
/// [`finalize`](crate::event_log) parks the run `AwaitingUser` with this reason
/// — visible, recoverable, never frozen `running` (the #498 trap). This is why
/// the pre-résilience code had to reach for the un-guarded `RunFailed`: a
/// `NodeFailed` on a never-started node was a guard no-op.
pub(super) async fn interrupt_spawn_before_start(
    deps: SpawnDeps<'_>,
    repo_root: &std::path::Path,
    run_id: &str,
    node_id: &str,
    iter: i64,
    orphan: Option<&(PathBuf, String)>,
    reason: &str,
) {
    interrupt_spawn_before_start_with_code(
        deps,
        repo_root,
        run_id,
        node_id,
        iter,
        orphan,
        "spawn_aborted",
        reason,
    )
    .await
}

/// [`interrupt_spawn_before_start`] with an explicit machine `reason_code` (#601):
/// [`code_of`] the error it failed on, [`HARNESS_BINARY_MISSING_CODE`] when the
/// sandbox image lacks the harness binary (#708) — a distinct code, because the fix
/// is the user's image, not a retry.
#[allow(clippy::too_many_arguments)]
pub(super) async fn interrupt_spawn_before_start_with_code(
    deps: SpawnDeps<'_>,
    repo_root: &std::path::Path,
    run_id: &str,
    node_id: &str,
    iter: i64,
    orphan: Option<&(PathBuf, String)>,
    code: &str,
    reason: &str,
) {
    error!("Run {run_id}: node {node_id} spawn aborted before NodeStarted — {code}: {reason}");
    if let Some((sub_worktree_dir, sub_branch)) = orphan {
        deps.runner
            .reap_orphan_sub_worktree(repo_root, sub_worktree_dir, sub_branch);
    }
    give_up(deps.runs, run_id, node_id, iter, code, reason).await;
}

/// Interrupt a run when a node spawn aborts *after* `NodeStarted` is appended
/// (#508). The iteration is already `Running`, so a `NodeInterrupted` is a legal
/// transition and IS appended: it moves the *node* to `Interrupted` (non
/// terminal, ADR-0049), closing the window where the liveness sweep would
/// rewrite it `Failed` with a false `session_died` cause and where `GET …/pane`
/// / boot_recovery could re-drive a `Running` node that has no session. The run
/// then parks `AwaitingUser` (derived in [`finalize`](crate::event_log)), never
/// `RunFailed`. The reap is gated on `orphan` (Some iff THIS spawn created the
/// sub-worktree — a reuse must destroy nothing; ADR-0037 §6). The order
/// (node-interrupt → reap) mirrors the #488 "terminal event first, reap second"
/// convention. `code` is the machine `reason_code`: [`code_of`] the error it
/// failed on, or [`HARNESS_BINARY_MISSING_CODE`] when the Runner the node
/// launched on has no binary for its harness.
#[allow(clippy::too_many_arguments)]
async fn interrupt_spawn_after_start(
    deps: SpawnDeps<'_>,
    repo_root: &std::path::Path,
    run_id: &str,
    node_id: &str,
    iter: i64,
    orphan: Option<&(PathBuf, String)>,
    code: &str,
    reason: &str,
) {
    error!("Run {run_id}: node {node_id} spawn failed after NodeStarted — {code}: {reason}");

    give_up(deps.runs, run_id, node_id, iter, code, reason).await;

    // Reap ONLY what this spawn created (gated; ADR-0037 §6 — a reuse loses
    // nothing). Not on a Runner that did not answer: the session may run there,
    // and comes back with its Runner; a relaunch elsewhere makes the
    // sub-worktree again.
    if code == RUNNER_UNREACHABLE {
        return;
    }
    if let Some((sub_worktree_dir, sub_branch)) = orphan {
        deps.runner
            .reap_orphan_sub_worktree(repo_root, sub_worktree_dir, sub_branch);
    }
}

/// What the launch of `command` that answered `error` came to, whoever asked
/// for it. Its `NodeStarted` is on the log: a failure is recorded, `orphan`,
/// the sub-worktree made for it, reaped.
pub(crate) async fn launch_failed(
    deps: SpawnDeps<'_>,
    command: &NodeCommand,
    orphan: Option<&(PathBuf, String)>,
    error: LaunchError,
) -> SpawnOutcome {
    let key = &command.key;
    let (run_id, node_id, iter) = (key.run_id.as_str(), key.node_id.as_str(), key.iter);
    let (code, reason) = match error {
        // #785 / ADR-0050 §2: `duplicate session` while the session of this very
        // `(run, node, iter)` is alive means a WINNER already runs this iteration —
        // this spawn is the benign loser, never a failure. The Runner tells it
        // apart (its launch guard, or tmux's duplicate session on a live one).
        // No `NodeInterrupted`, no `RunInterrupted`: parking the run
        // `spawn_aborted` over a healthy winner is exactly what the ADR forbids.
        // The redundant `NodeStarted` this loser appended is harmless to the
        // projection: `upsert_iteration` keeps ONE iteration row per `(node,
        // iter)`. Nothing is reaped either — the sub-worktree, if any, is the
        // winner's.
        LaunchError::AlreadyLaunched { reason } => {
            let reason = format!("node {node_id} iter {iter}: {reason}");
            warn!("Run {run_id}: {reason}");
            return SpawnOutcome::Refused { reason };
        }
        // The Runner has no binary for the harness: the fix is the
        // Runner's, said under its own code, as a sandbox image without it.
        LaunchError::HarnessMissing { reason } => (
            HARNESS_BINARY_MISSING_CODE,
            format!("node {node_id}: {reason}"),
        ),
        // #508: swallowed, it would leave the node projected `Running` with NO
        // session — the liveness sweep then rewrites it ~30s later with a false
        // `session_died` cause, and its caller answers a lying `200`. Fail loud
        // right here instead (ADR-0037 §1/§3).
        LaunchError::Failed(e) => (
            code_of(&e),
            format!(
                "failed to spawn tmux session {} for node {node_id}: {e:#}",
                command.session
            ),
        ),
    };
    let root = &command.repo;
    interrupt_spawn_after_start(deps, root, run_id, node_id, iter, orphan, code, &reason).await;
    SpawnOutcome::Failed { reason }
}

/// What a node says when the answer kept for it reached nobody.
const ANSWER_LOST: &str = "once resumed, answer it again: the answer kept for it was not delivered";

/// Record that the launch, or the resume, of `(node_id, iter)` is given up for
/// `reason`: the node is `Interrupted` by it, even when an earlier cause had
/// interrupted it already (CORE-763); an answer kept for it while its Run was
/// set aside is told lost each time. #601: the reason is `<code>: <prose>`, so
/// [`finalize`](crate::event_log) derives `awaiting_reason_code`.
pub(crate) async fn give_up(
    runs: &Runs,
    run_id: &str,
    node_id: &str,
    iter: i64,
    code: &str,
    reason: &str,
) {
    let interrupted = |reason: &str| event::Event {
        id: None,
        run_id: run_id.to_string(),
        ts: pdo_kernel::clock::now_iso(),
        kind: event::EventKind::NodeInterrupted,
        node_id: Some(node_id.to_string()),
        iter: Some(iter),
        payload: Some(serde_json::json!({
            "reason": format!("{code}: {reason}"),
            "reason_code": code,
            "source": event::SOURCE_SPAWN,
        })),
    };
    let mut events = load_events(runs, run_id).await.unwrap_or_default();
    // Read with it: it says whether the start before it ran a session.
    events.push(interrupted(reason));
    let interrupted = match kept_answer_lost(&events, node_id, iter) {
        true => interrupted(&format!("{reason}; {ANSWER_LOST}")),
        false => interrupted(reason),
    };
    if let Err(e) = append_event_with(runs, &interrupted).await {
        error!("Run {run_id}: failed to append NodeInterrupted of {node_id} ({code}): {e}");
    }
}
