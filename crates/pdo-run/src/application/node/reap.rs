//! The reap of a node's session once its iteration is over.

use std::sync::Arc;

use crate::application::events::reload_run_state;
use crate::application::scheduler::node_completion::retry_waiting_nodes;
use crate::application::supervision::detach_terminal_tail;
use crate::domain::state::NodeStatus;
use crate::Runs;

/// Freeze a NodeRun's pane now, while the session that asked for its terminal
/// transition still waits for the answer. A `script` node's shell exits as soon as
/// `pdo complete` / `pdo fail` returns, so the detached reap would find it gone and
/// keep no pane (CORE-232); that reap re-captures if the session is still there.
pub fn freeze_node_pane(
    state: &Runs,
    run_dir: &std::path::Path,
    run_id: &str,
    node_id: &str,
    iter: i64,
) -> bool {
    state.runner().freeze_pane(run_dir, run_id, node_id, iter)
}

/// Before a launch of `node_id` at `iter`, freeze the pane of its previous
/// iteration: its session may still run (a Runner presumed lost kills
/// nothing), and the launch stops it (ADR-0050 §2), so its terminal stays
/// readable from the frozen pane. Read by its number: a Retry invalidated the
/// node before relaunching it, so the Run no longer projects it. A previous
/// iteration that ended was reaped, pane frozen: its session is gone, and a
/// session gone writes nothing over that snapshot.
pub fn freeze_the_previous_iteration(
    state: &Runs,
    run: &crate::domain::state::RunState,
    node_id: &str,
    iter: i64,
) {
    if iter > 1 {
        let run_dir = crate::application::paths::run_dir(state, run);
        let previous = iter - 1;
        if !freeze_node_pane(state, &run_dir, &run.run_id, node_id, previous) {
            tracing::debug!(
                "run {}: {node_id} iter {previous}: no pane frozen before the launch of iter \
                 {iter} (its session is gone, or its Runner unreachable)",
                run.run_id
            );
        }
    }
}

/// Reap a NodeRun's tmux session on its terminal transition: the session
/// context snapshots its pane then kills it. Its Tentative ended: on the
/// embedded Runner, the Run's conversations are copied into its mirror.
pub fn reap_node_session(
    state: &Runs,
    run_dir: &std::path::Path,
    run_id: &str,
    node_id: &str,
    iter: i64,
    sandboxed: bool,
) {
    // The Runner freezes the pane, kills the session, and its process in the
    // Run's container when sandboxed (a bare tmux kill leaves it alive there).
    state
        .runner()
        .reap_node_session(run_dir, run_id, node_id, iter, sandboxed);
    crate::application::node::transcript_mirror::mirror_after_reap(state, run_id);
}

/// A commit SHA cut to git's own abbreviation length, for a human-facing reason
/// string. Never for comparison — the full SHAs live in the event payload.
pub fn short(sha: &str) -> &str {
    sha.get(..7).unwrap_or(sha)
}

/// Reap the session of a node whose completion just killed the Run.
///
/// Called from the refusal paths that park the Run — a merge-back conflict and a
/// failed delivery (#654). Those return a refusal *to a `pdo complete` running
/// inside the very session being killed*, so the kill has to outlive this request:
/// detached, exactly like `node_done`'s reap (#304, ADR-0023), or the response
/// never reaches the CLI and #490's exit codes lose their meaning.
///
/// Not called on the still-your-turn refusals (a missing output, a frontmatter
/// retry): those leave the Run alive and the agent free to fix and re-complete, so
/// its session is still doing something.
pub fn reap_dead_node_after_run_failure(
    state: &Arc<Runs>,
    run_dir: &std::path::Path,
    run_id: &str,
    node_id: &str,
    iter: i64,
    sandboxed: bool,
) {
    // The refusal ends a script's shell before the detached reap runs: freeze first.
    freeze_node_pane(state, run_dir, run_id, node_id, iter);
    let tail_state = state.clone();
    let tail_run_dir = run_dir.to_path_buf();
    let tail_run = run_id.to_string();
    let tail_node = node_id.to_string();
    detach_terminal_tail(
        "run_failed_reap",
        state.clone(),
        run_id.to_string(),
        node_id.to_string(),
        async move {
            // A person may have reopened the node by now (CORE-763): the
            // session of that name is then the one it resumed.
            if still_interrupted(&tail_state, &tail_run, &tail_node, iter).await {
                reap_node_session(
                    &tail_state,
                    &tail_run_dir,
                    &tail_run,
                    &tail_node,
                    iter,
                    sandboxed,
                );
            }
            // The run is dead, so its slot is free.
            retry_waiting_nodes(&tail_state).await;
        },
    );
}

/// Whether `(node_id, iter)` still stands as its refusal left it. A log that
/// cannot be read says nothing against it.
async fn still_interrupted(state: &Runs, run_id: &str, node_id: &str, iter: i64) -> bool {
    let Some((_, run)) = reload_run_state(state, run_id).await else {
        return true;
    };
    let node = run.nodes.get(node_id);
    node.and_then(|node| node.lap_status(iter))
        .is_none_or(|status| *status == NodeStatus::Interrupted)
}
