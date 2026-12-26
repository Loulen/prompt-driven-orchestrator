//! Transition guard for the event-log projection: *is this lifecycle event legal
//! given the currently projected run state?*
//!
//! Every emitter of node-lifecycle events must consult the guard **before**
//! appending. Don't compensate after the append — the projection has no undo.
//!
//! Keep the module pure: no IO, no clock, no DB.

use crate::domain::event::{Event, EventKind};
use crate::domain::state::{NodeStatus, RunState, RunStatus};

mod lifecycle;

use lifecycle::{
    validate_completion, validate_fail, validate_interrupt, validate_run_completed, validate_stale,
    validate_start,
};

/// Outcome of validating a lifecycle event against the projected state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The transition is legal: append it.
    Allow,
    /// The transition is a legal duplicate (e.g. a second completion of an
    /// already-completed iteration): skip the append AND any downstream
    /// re-evaluation, but do not surface an error.
    NoOp { reason: String },
    /// The transition is illegal: refuse the append and surface the reason to
    /// the caller (fail-fast, never silent).
    Reject { reason: RejectReason },
}

impl Verdict {
    fn noop(reason: impl Into<String>) -> Self {
        Verdict::NoOp {
            reason: reason.into(),
        }
    }

    fn reject(reason: RejectReason) -> Self {
        Verdict::Reject { reason }
    }
}

/// Why the transition guard refused a lifecycle event — **one variant per tested
/// condition**, never per narration. Add a variant only when the *predicate*
/// differs; two refusals that test the same thing share one, with `kind`
/// selecting the prose template.
///
/// `Display` is wire-visible: it reproduces the exact `message` clients already
/// receive, so don't reword it casually.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RejectReason {
    /// Lifecycle event with no `node_id`.
    MissingNodeId { kind: EventKind },
    /// The Run does not accept lifecycle events (not `Running`/`AwaitingUser`;
    /// a completion is also accepted on a `Paused` Run).
    /// Covers the completion and the start of a node, and the completion of the
    /// Run; `node_id`/`iter` feed the node completion's template only, and
    /// `kind` picks the template.
    RunNotLive {
        run_id: String,
        status: RunStatus,
        node_id: String,
        iter: i64,
        kind: EventKind,
    },
    /// Completion of the Run refused: its routing parked it, no branch reaches
    /// `End` ([`RunState::is_parked_by_routing`]).
    RunParkedByRouting { run_id: String, reason_code: String },
    /// Start refused: a **different** iteration holds the live slot, outside an
    /// open collection lap. Don't rename this `newer_iteration_live` (the
    /// ADR-0037 trap): the guard tests `live_iter != iter`, so `live_iter` may
    /// be **older** than `iter`.
    ConcurrentIterationLive {
        node_id: String,
        live_iter: i64,
        iter: i64,
    },
    /// Start refused: the iteration is already `Completed` (never redo it).
    IterationAlreadyCompleted { node_id: String, iter: i64 },
    /// Completion refused: the iteration exists but sits in a status one cannot
    /// complete from (`Stopped`/`Interrupted`/`Stale`). The operator's skip
    /// ([`operator_skip`]) is refused on `Stale` only.
    IterationNotCompletable {
        node_id: String,
        iter: i64,
        status: NodeStatus,
    },
    /// Completion refused: no iteration ever started.
    IterationNeverStarted { node_id: String, iter: i64 },
    /// Completion refused: the node is `waiting` for a session slot (CORE-527).
    /// It holds no session, so no agent can complete it — not `pdo complete`,
    /// not the turn-end auto-completion, not a completion a Runner relays —
    /// even when the iteration row a throttled Restart left reads `running`. A
    /// person or the Pipeline Manager still marks it done
    /// ([`operator_completion`]).
    NodeWaiting { node_id: String, iter: i64 },
}

impl std::fmt::Display for RejectReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RejectReason::MissingNodeId { kind } => {
                let verb = match kind {
                    EventKind::NodeCompleted | EventKind::NodeAutoCompleted => "completion",
                    EventKind::NodeStarted | EventKind::NodeWaiting => "start",
                    EventKind::NodeFailed => "fail",
                    EventKind::NodeInterrupted => "interrupt",
                    EventKind::NodeStale => "stale",
                    _ => "lifecycle",
                };
                write!(f, "{verb} event without node_id")
            }
            RejectReason::RunNotLive {
                run_id,
                status,
                node_id,
                iter,
                kind,
            } => match kind {
                EventKind::NodeCompleted | EventKind::NodeAutoCompleted => write!(
                    f,
                    "run {run_id} is {status:?}: cannot complete node {node_id} iter {iter} — resume the run first"
                ),
                EventKind::RunCompleted => {
                    write!(f, "run {run_id} is {status:?}: cannot complete it")
                }
                _ => write!(
                    f,
                    "run {run_id} is {status:?}: no scheduling on a non-running run — resume the run first"
                ),
            },
            RejectReason::RunParkedByRouting {
                run_id,
                reason_code,
            } => write!(
                f,
                "run {run_id} is parked by its routing ({reason_code}): cannot complete it"
            ),
            RejectReason::ConcurrentIterationLive {
                node_id,
                live_iter,
                iter,
            } => write!(
                f,
                "node {node_id} iter {live_iter} is still live: refusing concurrent iter {iter}"
            ),
            RejectReason::IterationAlreadyCompleted { node_id, iter } => write!(
                f,
                "node {node_id} iter {iter} already completed: refusing to re-run it"
            ),
            RejectReason::IterationNotCompletable {
                node_id,
                iter,
                status,
            } => write!(f, "node {node_id} iter {iter} is {status:?}: cannot complete"),
            RejectReason::IterationNeverStarted { node_id, iter } => write!(
                f,
                "node {node_id} iter {iter} was never started (no node_started event): cannot complete"
            ),
            RejectReason::NodeWaiting { node_id, iter } => write!(
                f,
                "node {node_id} iter {iter} is waiting for a session slot: it holds no session, \
                 so an agent cannot complete it; a person or the Pipeline Manager can mark it done"
            ),
        }
    }
}

fn run_accepts_lifecycle(status: &RunStatus) -> bool {
    matches!(status, RunStatus::Running | RunStatus::AwaitingUser)
}

/// The no-op reason when `(node_id, iter)` already holds a settled completion,
/// whatever the Run's status: `Completed`, or `Skipped`, which is a settled
/// completion too. A duplicate completion landing on it is a no-op, never a
/// reject.
///
/// Public because the completion command arms ask it *before* embedding a
/// re-open (ADR-0049): a duplicate on a terminal Run must leave the Run as it
/// was, not re-open it and then ignore the completion.
pub fn duplicate_completion(state: &RunState, node_id: &str, iter: i64) -> Option<String> {
    matches!(
        iteration_status(state, node_id, iter),
        Some(NodeStatus::Completed) | Some(NodeStatus::Skipped)
    )
    .then(|| {
        format!("node {node_id} iter {iter} is already completed: duplicate completion ignored")
    })
}

/// A completion is accepted on a `Paused` Run too: a pause launches nothing
/// new, but a node already running finishes. A `script` calls `pdo complete`
/// once, as its bash exits, so a refusal would lose its work with its session.
/// What the completion would launch waits for the resume (`complete_node`
/// does not advance a paused Run; `resume_run` re-evaluates its edges).
fn run_accepts_completion(status: &RunStatus) -> bool {
    run_accepts_lifecycle(status) || *status == RunStatus::Paused
}

fn iteration_status(state: &RunState, node_id: &str, iter: i64) -> Option<NodeStatus> {
    state
        .nodes
        .get(node_id)
        .and_then(|n| n.iterations.iter().find(|i| i.iter == iter))
        .map(|i| i.status.clone())
}

/// Whether iteration `iter` of `node_id` is `waiting` for a session slot
/// (CORE-527): the node-level marker, whatever its iteration row says — a
/// Restart throttled at the cap leaves the row `running`.
pub fn node_waiting(state: &RunState, node_id: &str, iter: i64) -> bool {
    state
        .nodes
        .get(node_id)
        .is_some_and(|node| node.status == NodeStatus::Waiting && node.iter == iter)
}

/// The `source` of a completion a person or the Pipeline Manager makes in an
/// agent's place: `mark_node_done`, the operator's local skip (`skip_node`),
/// the reachability auto-skip. Every other completion comes from the node's
/// agent (`pdo complete`, `pdo skip`, the `Stop` hook, the turn-end sweep, a
/// Runner relaying one of them).
pub const OPERATOR_COMPLETION_SOURCES: [&str; 3] = [
    crate::domain::state::MARK_NODE_DONE_SOURCE,
    crate::domain::state::SKIP_NODE_SOURCE,
    crate::domain::state::AUTO_SKIP_UNREACHABLE_SOURCE,
];

/// Whether `event` is a completion a person or the Pipeline Manager makes
/// ([`OPERATOR_COMPLETION_SOURCES`]).
pub fn operator_completion(event: &Event) -> bool {
    completion_source(event).is_some_and(|source| OPERATOR_COMPLETION_SOURCES.contains(&source))
}

/// Whether `event` is the operator's local skip (`skip_node`), the one
/// completion a `Stopped` or an `Interrupted` iteration accepts (CORE-658).
/// Its `source` says so, never its `skipped: true`: the `pdo skip` of the
/// node's agent and the reachability auto-skip carry that marker too.
pub fn operator_skip(event: &Event) -> bool {
    completion_source(event) == Some(crate::domain::state::SKIP_NODE_SOURCE)
}

/// Who completes, when the completion says so: its `source`.
fn completion_source(event: &Event) -> Option<&str> {
    event.payload.as_ref()?.get("source")?.as_str()
}

/// The iteration currently holding (or owed) a live agent session for this
/// node, if any: `Running` or `AwaitingUser` iteration rows, or the node-level
/// `Waiting` marker (throttled, no iteration row yet — #159).
pub fn live_iteration(state: &RunState, node_id: &str) -> Option<i64> {
    let node = state.nodes.get(node_id)?;
    if node.status == NodeStatus::Waiting {
        return Some(node.iter);
    }
    node.iterations
        .iter()
        .filter(|i| matches!(i.status, NodeStatus::Running | NodeStatus::AwaitingUser))
        .map(|i| i.iter)
        .max()
}

/// Whether iteration `iter` of `node_id` has started and not ended: `Running` or
/// `AwaitingUser`. Unlike [`live_iteration`], a `waiting` node's reservation does
/// not count — its re-drive is the spawn that starts it.
pub fn started_iteration(state: &RunState, node_id: &str, iter: i64) -> bool {
    state.nodes.get(node_id).is_some_and(|node| {
        node.iterations.iter().any(|i| {
            i.iter == iter && matches!(i.status, NodeStatus::Running | NodeStatus::AwaitingUser)
        })
    })
}

/// Validate a lifecycle event against the projected run state.
///
/// Non-lifecycle kinds are always allowed: the guard governs node lifecycle
/// transitions (`NodeStarted`, `NodeWaiting`, `NodeCompleted`,
/// `NodeAutoCompleted`, `NodeStale`) and the completion of the Run
/// (`RunCompleted`), not control-flow bookkeeping.
pub fn validate_transition(state: Option<&RunState>, event: &Event) -> Verdict {
    let Some(state) = state else {
        return Verdict::Allow;
    };

    match event.kind {
        EventKind::NodeCompleted | EventKind::NodeAutoCompleted => {
            validate_completion(state, event)
        }
        EventKind::NodeStarted | EventKind::NodeWaiting => validate_start(state, event),
        EventKind::NodeStale => validate_stale(state, event),
        EventKind::NodeFailed => validate_fail(state, event),
        EventKind::NodeInterrupted => validate_interrupt(state, event),
        EventKind::RunCompleted => validate_run_completed(state, event),
        _ => Verdict::Allow,
    }
}

/// Is `(node_id, iter)` a **parallel item lap** of a collection region whose
/// barrier is still open?
///
/// The single, narrow exemption to "a node has at most one live iteration": a
/// `kind: collection` region is a *parallel* fan-out of the same node
/// (ADR-0011 / ADR-0026), the exact shape the guard stops everywhere else.
/// Without the exemption, laps >= 2 are refused 1 ms after lap 1 starts, the
/// barrier never fires, and the Run wedges `running` with no live session.
///
/// Don't widen the scope — the chokepoint must keep holding for `restart_node`,
/// the liveness sweep and boot recovery:
/// - the region must exist in the projection and still be **open** (`!done`) —
///   once the barrier fires the node is a plain node again;
/// - `node_id` must be one the region **governs** (its entry or a member);
/// - `iter` must be a real lap index, `1..=total_items` — an out-of-range
///   iteration is not an item and stays refused.
///
/// Says nothing about *completed* laps: re-running a finished lap is refused by
/// the caller as it always was.
fn is_open_collection_lap(state: &RunState, node_id: &str, iter: i64) -> bool {
    state
        .collection_states
        .values()
        .any(|cs| !cs.done && iter >= 1 && iter <= cs.total_items && cs.governs(node_id))
}

/// Scheduler-side dedup for proposed `Spawn { node, iter }` actions on
/// re-evaluation paths (resume_run, extend_cycle, region routes, loop/foreach
/// body completion). A proposal is superfluous when the node already has a
/// live iteration — any iter, *including* the proposed one: a running session
/// must never be doubled by the scheduler (restart_node alone may re-spawn a
/// live iteration) — or when the proposed iteration has already completed.
///
/// Returns the human-readable reason when the proposal should be skipped.
pub fn spawn_superfluous(state: &RunState, node_id: &str, iter: i64) -> Option<String> {
    if let Some(live_iter) = live_iteration(state, node_id) {
        // A sibling item lap of an open collection region is concurrent work by
        // design; only a proposal for the live lap ITSELF is superfluous.
        if !(live_iter != iter && is_open_collection_lap(state, node_id, iter)) {
            return Some(format!(
                "node {node_id} iter {live_iter} is live: scheduler will not spawn iter {iter}"
            ));
        }
    }
    // A `Skipped` iteration is as settled as a `Completed` one — never re-spawn.
    if matches!(
        iteration_status(state, node_id, iter),
        Some(NodeStatus::Completed) | Some(NodeStatus::Skipped)
    ) {
        return Some(format!(
            "node {node_id} iter {iter} already completed: nothing to spawn"
        ));
    }
    None
}

/// Head-of-handler precondition for a **retry** (`node_retry`).
///
/// `node_retry` must call this as its FIRST gesture — before it stops the node and
/// before its two `invalidate_nodes`. A refusal landing any later leaves the
/// self-invalidation committed (`NodeInvalidated` is not a lifecycle transition,
/// so the guard never refuses it) and the node is gone from the projection with no
/// replacement: the "`pending` forever" freeze of #496.
///
/// Don't swap the predicate for a synthetic `NodeStarted` probe: retry
/// legitimately re-spawns a `Running` node (it stops it first) and a `Completed`
/// node (it advances to `iter+1`), both of which [`validate_start`] refuses. Ask
/// only what a retry shares with every spawn — is the Run live? — and let the
/// handler resolve concurrency itself.
///
/// `iter` feeds the refusal template only; the predicate ignores it.
pub fn retry_run_precondition(state: &RunState, node_id: &str, iter: i64) -> Option<RejectReason> {
    if run_accepts_lifecycle(&state.status) {
        return None;
    }
    Some(RejectReason::RunNotLive {
        run_id: state.run_id.clone(),
        status: state.status.clone(),
        node_id: node_id.to_string(),
        iter,
        kind: EventKind::NodeStarted,
    })
}

#[cfg(test)]
mod tests;
