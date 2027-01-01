//! The two halves of a node's completion: the pure head
//! [`evaluate_completion_head`] (which completion is legal) and the
//! side-effecting tail [`complete_node`] (record it, fire the node's edges).
//! Don't add side effects to the head: its purity is what lets the three
//! completion callers share it.

use crate::domain::{event, projection, state};
use tracing::{error, info};

use crate::application::events::load_events;
use crate::application::run_reset::reset_since_completion;
use crate::application::scheduler::node_completion::handle_node_completion;
use crate::application::scheduler::node_completion::retry_waiting_nodes;
use crate::application::scheduler::stall::{
    reconcile_run_level_stall, wait_for_a_refused_lap, StallPass,
};
use crate::domain::transition_guard;
use crate::Runs;

use super::advance::*;

/// Which order the completion tail runs the producer's edge-firing pass
/// ([`handle_node_completion`]) relative to the readiness sweep ([`advance_run`]).
///
/// The two orders are believed behavior-equivalent (the two passes cover disjoint
/// spawn sets and `spawn_node` re-validates every transition), but don't collapse
/// them to one variant without an order-equivalence integration test first —
/// nothing here would catch a divergence.
pub enum CompletionOrder {
    /// `node_done`: edges, then sweep.
    CompletionFirst,
    /// `mark_node_done` arm: sweep, then edges (the interactive node is already gone).
    SweepFirst,
}

/// What the completion tail did — lets each caller keep its own log line / HTTP
/// response while sharing the tail.
pub enum CompletionOutcome {
    /// `RunCompleted` was emitted on this call.
    RunCompleted,
    /// The run advanced but not all expected nodes are done yet — or it completed
    /// earlier in the same tail via an HNC `Complete`/`Halt` action — or it is
    /// paused and its advance waits for the resume. Either way the completion
    /// gate emitted nothing.
    StillRunning,
    Halted,
}

/// The three-way outcome of the pure completion **head** decision.
///
/// The caller's contract per variant:
/// - [`CompletionHead::Reject`] → a refusal (`409`), named by its reason.
/// - [`CompletionHead::NoOp`]   → `200 { ok, noop, reason }`.
/// - [`CompletionHead::Allow`]  → run your own side effects, append your own
///   `NodeCompleted`, drive your own tail.
pub enum CompletionHead {
    /// Typed, so a refusal the guard names (a `waiting` node, CORE-527) keeps
    /// its own slug on the wire; its `Display` is the historical prose.
    Reject {
        reason: transition_guard::RejectReason,
    },
    NoOp {
        reason: String,
    },
    Allow,
}

/// The shared, **pure** *head* of node completion by the node's **agent**
/// (`node_done`, `node_skip`).
///
/// Decides only *whether* the completion is legal: no DB, no tmux, no append, no
/// clock (the guard is ts-blind, so the probe carries an empty `ts`). Keep it
/// that way — see the module header.
///
/// `None` `run_state` yields `Allow`; each caller decides whether to admit it
/// (`node_done` and `node_skip` 404 *before* calling).
pub fn evaluate_completion_head(
    run_state: Option<&state::RunState>,
    run_id: &str,
    node_id: &str,
    iter: i64,
) -> CompletionHead {
    head_of(run_state, run_id, node_id, iter, None)
}

/// The completion head for `mark_node_done`, a person or the Pipeline Manager
/// completing a node in its agent's place: the probe carries its `source`, so
/// a `waiting` node (CORE-527) is `Allow`ed where an agent's completion is not.
///
/// Decided on `reopened`, the preview of the Run once reopened. `as_found`, the
/// Run before it, only corrects the reason of a refusal (CORE-723): don't let it
/// turn an acceptance into a refusal, nor the reverse.
pub fn evaluate_mark_done_head(
    as_found: &state::RunState,
    reopened: &state::RunState,
    run_id: &str,
    node_id: &str,
    iter: i64,
) -> CompletionHead {
    use transition_guard::{reason_as_found, RejectReason};

    let payload = serde_json::json!({ "source": state::MARK_NODE_DONE_SOURCE });
    match head_of(Some(reopened), run_id, node_id, iter, Some(payload)) {
        CompletionHead::Reject {
            reason: reason @ RejectReason::IterationNeverStarted { .. },
        } => CompletionHead::Reject {
            reason: reason_as_found(as_found, node_id, iter).unwrap_or(reason),
        },
        head => head,
    }
}

/// The completion head for a **local skip** by the operator: identical to
/// [`evaluate_completion_head`] but the probe carries `skipped: true` and its
/// `source`, so a node that never started — or that waits for a session slot —
/// is `Allow`ed: a skip legitimately satisfies a node stuck waiting on an
/// unreachable input.
pub fn evaluate_skip_completion_head(
    run_state: Option<&state::RunState>,
    run_id: &str,
    node_id: &str,
    iter: i64,
) -> CompletionHead {
    let payload = serde_json::json!({ "skipped": true, "source": state::SKIP_NODE_SOURCE });
    head_of(run_state, run_id, node_id, iter, Some(payload))
}

fn head_of(
    run_state: Option<&state::RunState>,
    run_id: &str,
    node_id: &str,
    iter: i64,
    payload: Option<serde_json::Value>,
) -> CompletionHead {
    let probe = event::Event {
        id: None,
        run_id: run_id.to_string(),
        ts: String::new(),
        kind: event::EventKind::NodeCompleted,
        node_id: Some(node_id.to_string()),
        iter: Some(iter),
        payload,
    };
    match transition_guard::validate_transition(run_state, &probe) {
        transition_guard::Verdict::Reject { reason } => CompletionHead::Reject { reason },
        transition_guard::Verdict::NoOp { reason } => CompletionHead::NoOp { reason },
        transition_guard::Verdict::Allow => CompletionHead::Allow,
    }
}

/// Is the Run `Paused` right now (a fresh read of its log)?
async fn run_is_paused(state: &Runs, run_id: &str) -> bool {
    load_events(state, run_id)
        .await
        .ok()
        .and_then(|events| projection::project(&events))
        .is_some_and(|run| run.status == state::RunStatus::Paused)
}

async fn was_reset(state: &Runs, run_id: &str, node_id: &str) -> bool {
    load_events(state, run_id)
        .await
        .is_ok_and(|events| reset_since_completion(&events, node_id))
}

/// Reload + re-project, then fire the just-completed producer's outgoing edges.
///
/// Don't pass the caller's projection through: `handle_node_completion` does not
/// re-project on its first pass, so it needs a fresh `events` slice.
pub(super) async fn fire_edges(state: &Runs, run_id: &str, completed_node_id: &str) {
    let events = match load_events(state, run_id).await {
        Ok(e) => e,
        Err(e) => {
            error!("complete_node: failed to load events for {run_id}: {e}");
            return;
        }
    };
    let Some(run_state) = projection::project(&events) else {
        return;
    };
    handle_node_completion(state, &run_state, run_id, completed_node_id, &events).await;
}

/// The shared post-`NodeCompleted` tail that drives a Run forward after one of
/// its nodes completes (ADR-0009).
///
/// PRECONDITION: the caller has already appended its `NodeCompleted` (plus any
/// companion events) and done any session reap. `completed_node_id` is the node
/// whose edges to fire.
///
/// `retry_waiting_nodes` is cross-run on purpose: a freed session slot can start a
/// `waiting` node in another run. Never call this tail from an all-runs/waiting
/// sweep — see [`maybe_complete_run`]'s single-emitter rule.
pub async fn complete_node(
    state: &Runs,
    run_id: &str,
    completed_node_id: &str,
    order: CompletionOrder,
    complete_when_awaiting_user: bool,
) -> CompletionOutcome {
    // A node may finish while its Run is paused (the transition guard admits
    // the completion): what it would launch waits. `resume_run` re-evaluates
    // the edges of every completed node, so the Run picks up from here.
    // Boxed, like the re-drive below it: this tail is inlined into large
    // command futures, and a debug build's stack is small.
    if Box::pin(run_is_paused(state, run_id)).await {
        info!("complete_node: run {run_id} is paused — {completed_node_id}'s edges fire on resume");
        // The node's session is gone: its slot goes to a throttled node of
        // another Run, as after any completion (nothing else re-drives them).
        Box::pin(retry_waiting_nodes(state)).await;
        return CompletionOutcome::StillRunning;
    }
    let advance = state.begin_advance(run_id).await;
    // A Retry went first and reset this node: what follows it is its next run's.
    if Box::pin(was_reset(state, run_id, completed_node_id)).await {
        info!("complete_node: {completed_node_id} of run {run_id} was reset since it completed");
        Box::pin(retry_waiting_nodes(state)).await;
        return CompletionOutcome::StillRunning;
    }
    match order {
        CompletionOrder::CompletionFirst => {
            fire_edges(state, run_id, completed_node_id).await;
            advance_run(state, run_id).await;
            retry_waiting_nodes(state).await;
        }
        CompletionOrder::SweepFirst => {
            advance_run(state, run_id).await;
            retry_waiting_nodes(state).await;
            fire_edges(state, run_id, completed_node_id).await;
        }
    }

    let events = match load_events(state, run_id).await {
        Ok(e) => e,
        Err(e) => {
            error!("complete_node: failed to reload events for {run_id}: {e}");
            return CompletionOutcome::StillRunning;
        }
    };
    let Some(run_state) = projection::project(&events) else {
        return CompletionOutcome::StillRunning;
    };
    if run_state.status == state::RunStatus::Halted {
        return CompletionOutcome::Halted;
    }
    let expected = expected_completion_node_ids(&run_state);
    if maybe_complete_run(
        state,
        run_id,
        &expected,
        &run_state,
        complete_when_awaiting_user,
    )
    .await
    {
        CompletionOutcome::RunCompleted
    } else {
        drop(advance);
        // First: the rest of the tail reads no cost, and would take the lap a cost
        // cap refuses for one about to open.
        Box::pin(wait_for_a_refused_lap(state, run_id)).await;
        // Nothing at work and nothing to start: the Run waits for its user now,
        // with the reason, not once the periodic sweep finds it idle.
        Box::pin(reconcile_run_level_stall(state, run_id, StallPass::Routed)).await;
        CompletionOutcome::StillRunning
    }
}
