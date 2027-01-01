//! What follows a node the operator ended in its agent's place
//! (`mark_node_done`, `skip_node`): its session ends, then the Run goes on.

use super::*;
use crate::application::supervision::detach_terminal_tail;

/// End the session of `iter` of `node_id`, whose end is recorded, then advance
/// the Run, and answer once both are done.
///
/// On its own task (ADR-0023): an agent may end its own node, and the reap then
/// kills the `pdo` that made this request. The request dies there, the Run goes
/// on. Still this gesture's own: what it starts names its Actor.
///
/// The reap comes first: a node ended by the operator keeps no live pane, and
/// its agent is gone before the next nodes start in the same worktree.
pub(super) async fn hand_over(
    state: &Arc<Runs>,
    run_state: &state::RunState,
    node_id: &str,
    iter: i64,
    caller: &'static str,
    complete_when_awaiting_user: bool,
) {
    let (done, finished) = tokio::sync::oneshot::channel::<()>();
    let tail_state = state.clone();
    let run_dir = crate::application::paths::run_dir(state, run_state);
    let sandboxed = !run_state.sandbox.is_off();
    let (run_id, node_id) = (run_state.run_id.clone(), node_id.to_string());
    let (tail_run, tail_node) = (run_id.clone(), node_id.clone());
    let tail = crate::application::gesture::carried(async move {
        reap_node_session(
            &tail_state,
            &run_dir,
            &tail_run,
            &tail_node,
            iter,
            sandboxed,
        );
        // `SweepFirst`: advance the run + re-drive throttled waiters, THEN fire
        // this node's edges, then the single completion gate.
        // Boxed: a debug build polls its callers on a small stack.
        Box::pin(run_advance::complete_node(
            &tail_state,
            &tail_run,
            &tail_node,
            run_advance::CompletionOrder::SweepFirst,
            complete_when_awaiting_user,
        ))
        .await;
        // Nobody listens once the request is gone.
        let _ = done.send(());
    });
    detach_terminal_tail(caller, state.clone(), run_id, node_id, tail);
    // An error is a panic of the tail, which it recorded on the Run itself.
    let _ = finished.await;
}
