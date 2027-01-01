//! Transition guard for the event-log projection: *is this lifecycle event legal
//! given the currently projected run state?*
//!
//! Every emitter of node-lifecycle events must consult the guard **before**
//! appending. Don't compensate after the append — the projection has no undo.
//!
//! Keep the module pure: no IO, no clock, no DB.

use crate::domain::event::{Event, EventKind};
use crate::domain::state::{NodeState, NodeStatus, RunState, RunStatus};

mod lifecycle;

pub use lifecycle::reason_as_found;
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

pub(crate) fn run_accepts_lifecycle(status: &RunStatus) -> bool {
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
/// Restart throttled at the cap leaves the row `running`. For an item of a
/// collection, its own row: the ones at work beside it complete (CORE-675).
pub fn node_waiting(state: &RunState, node_id: &str, iter: i64) -> bool {
    state
        .nodes
        .get(node_id)
        .is_some_and(|node| node.lap_waits(iter))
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
    state.is_open_item(node_id, iter)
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
    // A sibling item lap of an open collection region is concurrent work by
    // design; only a proposal for a lap at work, or waiting for its slot, ITSELF
    // is superfluous.
    let live = if is_open_collection_lap(state, node_id, iter) {
        let own = |node: &NodeState| node.lap_is_at_work(iter) || node.lap_waits(iter);
        state.nodes.get(node_id).is_some_and(own).then_some(iter)
    } else {
        live_iteration(state, node_id)
    };
    if let Some(live_iter) = live {
        return Some(format!(
            "node {node_id} iter {live_iter} is live: scheduler will not spawn iter {iter}"
        ));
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
mod tests {
    use super::*;
    use crate::domain::projection::project;
    use pdo_kernel::clock::now_iso;

    fn ev(kind: EventKind, node_id: Option<&str>, iter: Option<i64>) -> Event {
        let payload = if kind == EventKind::RunStarted {
            Some(serde_json::json!({ "pipeline_name": "test" }))
        } else {
            None
        };
        Event {
            id: None,
            run_id: "run-1".into(),
            ts: now_iso(),
            kind,
            node_id: node_id.map(String::from),
            iter,
            payload,
        }
    }

    fn state_from(events: &[Event]) -> RunState {
        project(events).expect("projected state")
    }

    fn assert_reject(verdict: Verdict, expected_fragment: &str) {
        match verdict {
            Verdict::Reject { reason } => {
                let rendered = reason.to_string();
                assert!(
                    rendered.contains(expected_fragment),
                    "reject reason {rendered:?} should mention {expected_fragment:?}"
                );
            }
            other => panic!("expected Reject, got {other:?}"),
        }
    }

    fn assert_noop(verdict: Verdict) {
        assert!(
            matches!(verdict, Verdict::NoOp { .. }),
            "expected NoOp, got {verdict:?}"
        );
    }

    #[test]
    fn duplicate_completion_of_completed_iteration_is_noop() {
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
            ev(EventKind::NodeCompleted, Some("worker"), Some(1)),
        ]);
        let verdict = validate_transition(
            Some(&state),
            &ev(EventKind::NodeCompleted, Some("worker"), Some(1)),
        );
        assert_noop(verdict);
    }

    #[test]
    fn completion_of_running_iteration_is_allowed() {
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
        ]);
        let verdict = validate_transition(
            Some(&state),
            &ev(EventKind::NodeCompleted, Some("worker"), Some(1)),
        );
        assert_eq!(verdict, Verdict::Allow);
    }

    #[test]
    fn completion_of_never_started_iteration_is_rejected() {
        let state = state_from(&[ev(EventKind::RunStarted, None, None)]);
        let verdict = validate_transition(
            Some(&state),
            &ev(EventKind::NodeCompleted, Some("ghost"), Some(1)),
        );
        assert_reject(verdict, "never started");
    }

    #[test]
    fn skip_completion_of_never_started_iteration_is_allowed() {
        // The one exception to "a completion needs a start".
        let state = state_from(&[ev(EventKind::RunStarted, None, None)]);
        let mut skip = ev(EventKind::NodeCompleted, Some("orphan"), Some(1));
        skip.payload = Some(serde_json::json!({ "skipped": true }));
        assert_eq!(validate_transition(Some(&state), &skip), Verdict::Allow);
    }

    #[test]
    fn skip_completion_of_an_already_completed_iteration_still_noops() {
        let mut done = ev(EventKind::NodeCompleted, Some("orphan"), Some(1));
        done.payload = Some(serde_json::json!({ "skipped": true }));
        let state = state_from(&[ev(EventKind::RunStarted, None, None), done.clone()]);
        assert_noop(validate_transition(Some(&state), &done));
    }

    #[test]
    fn completion_of_unstarted_higher_iteration_is_rejected() {
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
        ]);
        let verdict = validate_transition(
            Some(&state),
            &ev(EventKind::NodeCompleted, Some("worker"), Some(2)),
        );
        assert_reject(verdict, "never started");
    }

    #[test]
    fn completion_on_failed_run_is_rejected() {
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
            ev(EventKind::RunFailed, None, None),
        ]);
        let verdict = validate_transition(
            Some(&state),
            &ev(EventKind::NodeCompleted, Some("worker"), Some(1)),
        );
        assert_reject(verdict, "resume the run");
    }

    #[test]
    fn completion_on_a_paused_run_is_allowed_but_a_start_is_not() {
        // A pause launches nothing new; a node already running when it came
        // still finishes. A `script` calls `pdo complete` once, as its bash
        // exits: refusing it would lose the work (the session is gone).
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
            ev(EventKind::RunPaused, None, None),
        ]);
        for kind in [EventKind::NodeCompleted, EventKind::NodeAutoCompleted] {
            let verdict = validate_transition(Some(&state), &ev(kind, Some("worker"), Some(1)));
            assert_eq!(verdict, Verdict::Allow);
        }
        let verdict = validate_transition(
            Some(&state),
            &ev(EventKind::NodeStarted, Some("other"), Some(1)),
        );
        assert_reject(verdict, "resume the run");
    }

    #[test]
    fn completion_of_failed_iteration_is_allowed() {
        // Fixing outputs by hand then marking done is a supported recovery path.
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
            ev(EventKind::NodeFailed, Some("worker"), Some(1)),
        ]);
        let verdict = validate_transition(
            Some(&state),
            &ev(EventKind::NodeCompleted, Some("worker"), Some(1)),
        );
        assert_eq!(verdict, Verdict::Allow);
    }

    #[test]
    fn auto_completion_follows_completion_rules() {
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
            ev(EventKind::NodeCompleted, Some("worker"), Some(1)),
        ]);
        let verdict = validate_transition(
            Some(&state),
            &ev(EventKind::NodeAutoCompleted, Some("worker"), Some(1)),
        );
        assert_noop(verdict);
    }

    #[test]
    fn start_while_another_iteration_is_live_is_rejected() {
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(2)),
        ]);
        let verdict = validate_transition(
            Some(&state),
            &ev(EventKind::NodeStarted, Some("worker"), Some(3)),
        );
        assert_reject(verdict, "still live");
    }

    #[test]
    fn restart_of_the_live_iteration_is_allowed() {
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(2)),
        ]);
        let verdict = validate_transition(
            Some(&state),
            &ev(EventKind::NodeStarted, Some("worker"), Some(2)),
        );
        assert_eq!(verdict, Verdict::Allow);
    }

    #[test]
    fn restart_of_older_iter_while_newer_is_live_is_rejected() {
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("griller"), Some(1)),
            ev(EventKind::NodeCompleted, Some("griller"), Some(1)),
            ev(EventKind::NodeStarted, Some("griller"), Some(2)),
        ]);
        let verdict = validate_transition(
            Some(&state),
            &ev(EventKind::NodeStarted, Some("griller"), Some(1)),
        );
        assert_reject(verdict, "still live");
    }

    #[test]
    fn start_of_already_completed_iteration_is_rejected() {
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
            ev(EventKind::NodeCompleted, Some("worker"), Some(1)),
        ]);
        let verdict = validate_transition(
            Some(&state),
            &ev(EventKind::NodeStarted, Some("worker"), Some(1)),
        );
        assert_reject(verdict, "already completed");
    }

    #[test]
    fn start_on_failed_run_is_rejected() {
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::RunFailed, None, None),
        ]);
        let verdict = validate_transition(
            Some(&state),
            &ev(EventKind::NodeStarted, Some("worker"), Some(1)),
        );
        assert_reject(verdict, "non-running run");
    }

    #[test]
    fn start_on_completed_run_is_rejected() {
        // Backstop: a re-evaluation path (resume_run on a finished run) must not
        // re-spawn an already satisfied node/loop.
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
            ev(EventKind::NodeCompleted, Some("worker"), Some(1)),
            ev(EventKind::RunCompleted, None, None),
        ]);
        let verdict = validate_transition(
            Some(&state),
            &ev(EventKind::NodeStarted, Some("worker"), Some(2)),
        );
        assert_reject(verdict, "non-running run");
    }

    /// ADR-0035: a legal duplicate is a no-op whatever became of the Run. A
    /// refusal would tell the agent of a completed node that it failed.
    #[test]
    fn duplicate_completion_on_a_finished_run_is_noop() {
        let skipped = Event {
            payload: Some(serde_json::json!({ "skipped": true })),
            ..ev(EventKind::NodeCompleted, Some("worker"), Some(1))
        };
        let settled = [
            (
                vec![
                    ev(EventKind::NodeStarted, Some("worker"), Some(1)),
                    ev(EventKind::NodeCompleted, Some("worker"), Some(1)),
                ],
                NodeStatus::Completed,
            ),
            // Only a node that never started reads `Skipped` (#620).
            (vec![skipped], NodeStatus::Skipped),
        ];
        for (node_events, node_status) in settled {
            for (end, run_status) in [
                (EventKind::RunCompleted, RunStatus::Completed),
                (EventKind::RunFailed, RunStatus::Failed),
                (EventKind::RunHalted, RunStatus::Halted),
                (EventKind::RunSkipped, RunStatus::Skipped),
                (EventKind::RunArchived, RunStatus::Archived),
            ] {
                let mut events = vec![ev(EventKind::RunStarted, None, None)];
                events.extend(node_events.clone());
                events.push(ev(end, None, None));
                let state = state_from(&events);
                assert_eq!(state.status, run_status);
                assert_eq!(
                    iteration_status(&state, "worker", 1),
                    Some(node_status.clone())
                );
                for kind in [EventKind::NodeCompleted, EventKind::NodeAutoCompleted] {
                    assert_noop(validate_transition(
                        Some(&state),
                        &ev(kind, Some("worker"), Some(1)),
                    ));
                }
            }
        }
    }

    #[test]
    fn start_of_fresh_node_is_allowed() {
        let state = state_from(&[ev(EventKind::RunStarted, None, None)]);
        let verdict = validate_transition(
            Some(&state),
            &ev(EventKind::NodeStarted, Some("worker"), Some(1)),
        );
        assert_eq!(verdict, Verdict::Allow);
    }

    #[test]
    fn start_of_next_iter_after_completed_iter_is_allowed() {
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
            ev(EventKind::NodeCompleted, Some("worker"), Some(1)),
        ]);
        let verdict = validate_transition(
            Some(&state),
            &ev(EventKind::NodeStarted, Some("worker"), Some(2)),
        );
        assert_eq!(verdict, Verdict::Allow);
    }

    #[test]
    fn promotion_of_waiting_node_at_same_iter_is_allowed() {
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeWaiting, Some("worker"), Some(1)),
        ]);
        let verdict = validate_transition(
            Some(&state),
            &ev(EventKind::NodeStarted, Some("worker"), Some(1)),
        );
        assert_eq!(verdict, Verdict::Allow);
    }

    fn with_source(mut event: Event, source: &str) -> Event {
        event.payload = Some(serde_json::json!({ "source": source }));
        event
    }

    /// CORE-527: a Restart throttled at the cap leaves the iteration row
    /// `running` under a `waiting` node; the late completion of the session it
    /// replaced must not land.
    fn restart_throttled() -> RunState {
        state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
            ev(EventKind::NodeWaiting, Some("worker"), Some(1)),
        ])
    }

    #[test]
    fn an_agent_completion_of_a_waiting_node_is_refused_by_name() {
        let state = restart_throttled();
        assert_eq!(
            iteration_status(&state, "worker", 1),
            Some(NodeStatus::Running),
            "the throttled Restart left the row running"
        );
        for kind in [EventKind::NodeCompleted, EventKind::NodeAutoCompleted] {
            match validate_transition(Some(&state), &ev(kind, Some("worker"), Some(1))) {
                Verdict::Reject {
                    reason: RejectReason::NodeWaiting { node_id, iter },
                } => assert_eq!((node_id.as_str(), iter), ("worker", 1)),
                other => panic!("expected NodeWaiting, got {other:?}"),
            }
        }
        // `pdo skip` of the old session: the same refusal.
        let mut skip = ev(EventKind::NodeCompleted, Some("worker"), Some(1));
        skip.payload = Some(serde_json::json!({ "skipped": true, "reason": "nothing" }));
        assert_reject(
            validate_transition(Some(&state), &skip),
            "waiting for a session slot",
        );
        // The children binding is the daemon on the agent's behalf: refused too.
        assert_reject(
            validate_transition(
                Some(&state),
                &with_source(
                    ev(EventKind::NodeCompleted, Some("worker"), Some(1)),
                    "children_settled",
                ),
            ),
            "waiting for a session slot",
        );
    }

    /// CORE-675: item 1 of a collection works while item 2 waits for a slot. The
    /// first completes; the second starts, and nobody else asks for either.
    #[test]
    fn an_item_that_waits_holds_back_none_at_work() {
        let mut fanned_out = ev(EventKind::CollectionStarted, None, None);
        fanned_out.payload = Some(serde_json::json!({
            "region_id": "c", "total_items": 3, "entry": "worker", "members": ["worker"],
        }));
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            fanned_out,
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
            ev(EventKind::NodeWaiting, Some("worker"), Some(2)),
        ]);
        let verdict =
            |kind, iter| validate_transition(Some(&state), &ev(kind, Some("worker"), Some(iter)));
        assert_eq!(verdict(EventKind::NodeCompleted, 1), Verdict::Allow);
        assert_reject(
            verdict(EventKind::NodeCompleted, 2),
            "waiting for a session slot",
        );
        assert_eq!(verdict(EventKind::NodeStarted, 2), Verdict::Allow);
        assert!(spawn_superfluous(&state, "worker", 1).is_some());
        assert!(spawn_superfluous(&state, "worker", 2).is_some());
        assert_eq!(spawn_superfluous(&state, "worker", 3), None);
    }

    #[test]
    fn a_person_or_the_manager_marks_a_waiting_node_done() {
        let throttled_restart = restart_throttled();
        let never_started = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeWaiting, Some("worker"), Some(1)),
        ]);
        for state in [&throttled_restart, &never_started] {
            for source in OPERATOR_COMPLETION_SOURCES {
                let done = with_source(
                    ev(EventKind::NodeCompleted, Some("worker"), Some(1)),
                    source,
                );
                assert_eq!(validate_transition(Some(state), &done), Verdict::Allow);
            }
        }
    }

    /// `worker` iteration 1 started, then ended by `kind`.
    fn ended_by(kind: EventKind) -> Vec<Event> {
        vec![
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
            ev(kind, Some("worker"), Some(1)),
        ]
    }

    fn completion_with(payload: serde_json::Value) -> Event {
        let mut event = ev(EventKind::NodeCompleted, Some("worker"), Some(1));
        event.payload = Some(payload);
        event
    }

    fn operator_skips_worker() -> Event {
        completion_with(serde_json::json!({ "source": "skip_node", "skipped": true }))
    }

    #[test]
    fn the_operator_skips_a_stopped_or_an_interrupted_iteration() {
        for kind in [EventKind::NodeStopped, EventKind::NodeInterrupted] {
            let state = state_from(&ended_by(kind.clone()));
            assert_eq!(
                validate_transition(Some(&state), &operator_skips_worker()),
                Verdict::Allow,
                "{kind:?}"
            );
        }
    }

    #[test]
    fn no_other_completion_settles_a_stopped_or_an_interrupted_iteration() {
        for (kind, name) in [
            (EventKind::NodeStopped, "Stopped"),
            (EventKind::NodeInterrupted, "Interrupted"),
        ] {
            let state = state_from(&ended_by(kind));
            for payload in [
                serde_json::json!({}),
                // `pdo skip`, by the node's agent.
                serde_json::json!({ "skipped": true, "reason": "nothing" }),
                serde_json::json!({ "source": "mark_node_done" }),
                serde_json::json!({ "source": "auto_skip_unreachable", "skipped": true }),
                serde_json::json!({ "source": "children_settled" }),
            ] {
                match validate_transition(Some(&state), &completion_with(payload.clone())) {
                    Verdict::Reject { reason } => {
                        assert!(
                            matches!(reason, RejectReason::IterationNotCompletable { .. }),
                            "{payload}: {reason:?}"
                        );
                        assert_eq!(
                            reason.to_string(),
                            format!("node worker iter 1 is {name}: cannot complete")
                        );
                    }
                    other => panic!("{name}, {payload}: expected Reject, got {other:?}"),
                }
            }
        }
    }

    #[test]
    fn the_operator_does_not_skip_a_stale_iteration() {
        let state = state_from(&ended_by(EventKind::NodeStale));
        assert_reject(
            validate_transition(Some(&state), &operator_skips_worker()),
            "is Stale: cannot complete",
        );
    }

    #[test]
    fn the_operator_skips_a_stopped_iteration_of_a_paused_run_not_of_an_archived_one() {
        let mut state = state_from(&ended_by(EventKind::NodeStopped));
        state.status = RunStatus::Paused;
        assert_eq!(
            validate_transition(Some(&state), &operator_skips_worker()),
            Verdict::Allow
        );
        state.status = RunStatus::Archived;
        assert!(matches!(
            validate_transition(Some(&state), &operator_skips_worker()),
            Verdict::Reject {
                reason: RejectReason::RunNotLive { .. }
            }
        ));
    }

    #[test]
    fn a_waiting_node_marked_done_reads_completed() {
        let mut events = vec![
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeWaiting, Some("worker"), Some(1)),
        ];
        events.push(with_source(
            ev(EventKind::NodeCompleted, Some("worker"), Some(1)),
            "mark_node_done",
        ));
        let state = state_from(&events);
        assert_eq!(state.nodes["worker"].status, NodeStatus::Completed);
        assert_eq!(
            iteration_status(&state, "worker", 1),
            Some(NodeStatus::Completed)
        );
        assert!(live_iteration(&state, "worker").is_none());
        assert!(spawn_superfluous(&state, "worker", 1).is_some());
    }

    #[test]
    fn start_of_other_iter_while_node_is_waiting_is_rejected() {
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeWaiting, Some("worker"), Some(1)),
        ]);
        let verdict = validate_transition(
            Some(&state),
            &ev(EventKind::NodeStarted, Some("worker"), Some(2)),
        );
        assert_reject(verdict, "still live");
    }

    #[test]
    fn restart_of_failed_iteration_is_allowed() {
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
            ev(EventKind::NodeFailed, Some("worker"), Some(1)),
            ev(EventKind::RunResumed, None, None),
        ]);
        let verdict = validate_transition(
            Some(&state),
            &ev(EventKind::NodeStarted, Some("worker"), Some(1)),
        );
        assert_eq!(verdict, Verdict::Allow);
    }

    #[test]
    fn stale_on_completed_iteration_is_noop() {
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
            ev(EventKind::NodeCompleted, Some("worker"), Some(1)),
        ]);
        let verdict = validate_transition(
            Some(&state),
            &ev(EventKind::NodeStale, Some("worker"), Some(1)),
        );
        assert_noop(verdict);
    }

    #[test]
    fn stale_on_running_iteration_is_allowed() {
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
        ]);
        let verdict = validate_transition(
            Some(&state),
            &ev(EventKind::NodeStale, Some("worker"), Some(1)),
        );
        assert_eq!(verdict, Verdict::Allow);
    }

    #[test]
    fn fail_on_completed_iteration_is_noop() {
        // The detector snapshots, then emits; a node that completed in between
        // must not be overwritten.
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
            ev(EventKind::NodeCompleted, Some("worker"), Some(1)),
        ]);
        let verdict = validate_transition(
            Some(&state),
            &ev(EventKind::NodeFailed, Some("worker"), Some(1)),
        );
        assert_noop(verdict);
    }

    #[test]
    fn fail_on_running_iteration_is_allowed() {
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
        ]);
        let verdict = validate_transition(
            Some(&state),
            &ev(EventKind::NodeFailed, Some("worker"), Some(1)),
        );
        assert_eq!(verdict, Verdict::Allow);
    }

    #[test]
    fn fail_on_never_started_iteration_is_noop() {
        let state = state_from(&[ev(EventKind::RunStarted, None, None)]);
        let verdict = validate_transition(
            Some(&state),
            &ev(EventKind::NodeFailed, Some("ghost"), Some(1)),
        );
        assert_noop(verdict);
    }

    #[test]
    fn interrupt_on_running_iteration_is_allowed() {
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
        ]);
        assert_eq!(
            validate_transition(
                Some(&state),
                &ev(EventKind::NodeInterrupted, Some("worker"), Some(1))
            ),
            Verdict::Allow
        );
    }

    #[test]
    fn interrupt_on_never_started_iteration_is_allowed() {
        // ADR-0050 §1: unlike NodeFailed, a before-start abort is ALLOWED so the
        // projection can materialise the node and park the run visibly.
        let state = state_from(&[ev(EventKind::RunStarted, None, None)]);
        assert_eq!(
            validate_transition(
                Some(&state),
                &ev(EventKind::NodeInterrupted, Some("ghost"), Some(1))
            ),
            Verdict::Allow
        );
    }

    /// CORE-763: a « Reopen » given up says why, over the death it follows.
    #[test]
    fn a_launch_given_up_replaces_the_cause_of_an_interrupted_iteration() {
        let interrupted = |reason: &str, source: &str| {
            let mut event = ev(EventKind::NodeInterrupted, Some("worker"), Some(1));
            event.payload = Some(serde_json::json!({ "reason": reason, "source": source }));
            event
        };
        let started = ev(EventKind::NodeStarted, Some("worker"), Some(1));
        for before in [vec![], vec![started]] {
            let mut log = vec![ev(EventKind::RunStarted, None, None)];
            log.extend(before);
            log.push(interrupted("session_died: gone", "sweep"));
            let state = state_from(&log);
            let verdict = |event| validate_transition(Some(&state), &event);
            let missing = "harness_binary_missing: x";
            assert_eq!(verdict(interrupted(missing, "spawn")), Verdict::Allow);
            assert_noop(verdict(interrupted("session_died: gone", "spawn")));
            assert_noop(verdict(interrupted(missing, "sweep")));
        }
        let mut log = vec![ev(EventKind::RunStarted, None, None)];
        log.push(ev(EventKind::NodeStarted, Some("worker"), Some(1)));
        log.push(ev(EventKind::NodeCompleted, Some("worker"), Some(1)));
        let done = state_from(&log);
        let given_up = interrupted("harness_unknown: x", "spawn");
        assert_noop(validate_transition(Some(&done), &given_up));
    }

    #[test]
    fn interrupt_on_completed_iteration_is_noop() {
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
            ev(EventKind::NodeCompleted, Some("worker"), Some(1)),
        ]);
        assert_noop(validate_transition(
            Some(&state),
            &ev(EventKind::NodeInterrupted, Some("worker"), Some(1)),
        ));
    }

    #[test]
    fn spawn_proposal_for_running_node_is_superfluous_at_any_iter() {
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("b"), Some(1)),
        ]);
        assert!(spawn_superfluous(&state, "b", 1).is_some());
        // No concurrent second iteration.
        assert!(spawn_superfluous(&state, "b", 2).is_some());
    }

    #[test]
    fn spawn_proposal_for_completed_iteration_is_superfluous() {
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("b"), Some(1)),
            ev(EventKind::NodeCompleted, Some("b"), Some(1)),
        ]);
        assert!(spawn_superfluous(&state, "b", 1).is_some());
        assert!(spawn_superfluous(&state, "b", 2).is_none());
    }

    #[test]
    fn spawn_proposal_for_fresh_or_failed_node_is_not_superfluous() {
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("f"), Some(1)),
            ev(EventKind::NodeFailed, Some("f"), Some(1)),
            ev(EventKind::RunResumed, None, None),
        ]);
        assert!(spawn_superfluous(&state, "never-ran", 1).is_none());
        assert!(spawn_superfluous(&state, "f", 1).is_none());
    }

    #[test]
    fn spawn_proposal_for_waiting_node_is_superfluous() {
        // A throttled node is owned by retry_waiting_nodes.
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeWaiting, Some("w"), Some(1)),
        ]);
        assert!(spawn_superfluous(&state, "w", 1).is_some());
    }

    /// `collection_started` for a single-member region over `total` items.
    fn collection_started(total: i64) -> Event {
        let mut e = ev(EventKind::CollectionStarted, None, None);
        e.payload = Some(serde_json::json!({
            "region_id": "fan",
            "entry": "worker",
            "members": ["worker"],
            "total_items": total,
        }));
        e
    }

    #[test]
    fn sibling_item_laps_of_an_open_collection_region_may_run_concurrently() {
        // ADR-0011 / ADR-0026: `Spawn { entry, iter: 1..=total }` in one burst.
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            collection_started(3),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
        ]);
        for iter in [2, 3] {
            assert_eq!(
                validate_transition(
                    Some(&state),
                    &ev(EventKind::NodeStarted, Some("worker"), Some(iter))
                ),
                Verdict::Allow,
                "lap {iter} of a 3-item region must start alongside lap 1"
            );
        }
    }

    #[test]
    fn a_completed_item_lap_is_never_re_run() {
        // The exemption covers concurrency, not resurrection.
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            collection_started(2),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
            ev(EventKind::NodeCompleted, Some("worker"), Some(1)),
            ev(EventKind::NodeStarted, Some("worker"), Some(2)),
        ]);
        assert_reject(
            validate_transition(
                Some(&state),
                &ev(EventKind::NodeStarted, Some("worker"), Some(1)),
            ),
            "already completed",
        );
    }

    #[test]
    fn a_node_outside_the_region_keeps_the_concurrency_refusal() {
        // The narrowness the other callers depend on: an open region exempts ITS
        // members and nobody else.
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            collection_started(3),
            ev(EventKind::NodeStarted, Some("outsider"), Some(1)),
        ]);
        assert_reject(
            validate_transition(
                Some(&state),
                &ev(EventKind::NodeStarted, Some("outsider"), Some(2)),
            ),
            "still live",
        );
    }

    #[test]
    fn spawn_proposal_for_a_sibling_item_lap_is_not_superfluous() {
        // Re-evaluation must be able to propose an unstarted lap even while a
        // sibling lap holds a session.
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            collection_started(2),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
        ]);
        assert!(spawn_superfluous(&state, "worker", 2).is_none());
        // Re-proposing the LIVE lap is still superfluous.
        assert!(spawn_superfluous(&state, "worker", 1).is_some());
        assert!(spawn_superfluous(&state, "worker", 3).is_some());
    }

    #[test]
    fn retry_precondition_refuses_a_terminal_run_with_resume_prose() {
        // The #496 incident: Play on a node of a Failed run. ADR-0035 reuses this
        // prose verbatim, so the message text is load-bearing.
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
            ev(EventKind::RunFailed, None, None),
        ]);
        let reason =
            retry_run_precondition(&state, "worker", 2).expect("a Failed run must refuse a retry");
        assert!(matches!(reason, RejectReason::RunNotLive { .. }));
        assert!(reason.to_string().contains("resume the run first"));
    }

    #[test]
    fn retry_precondition_allows_a_running_node_on_a_live_run() {
        // What a synthetic `NodeStarted` probe would break: a still-`Running` node
        // on a live Run. The handler stops it first.
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
        ]);
        assert!(retry_run_precondition(&state, "worker", 2).is_none());
    }

    #[test]
    fn retry_precondition_allows_a_completed_node_on_a_live_run() {
        // Likewise: retrying a `Completed` node advances to `iter+1`.
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
            ev(EventKind::NodeCompleted, Some("worker"), Some(1)),
        ]);
        assert!(retry_run_precondition(&state, "worker", 2).is_none());
    }

    #[test]
    fn retry_precondition_refuses_a_paused_run() {
        // A Paused run is refused too: no implicit resume (ADR-0009).
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
            ev(EventKind::RunPaused, None, None),
        ]);
        assert!(retry_run_precondition(&state, "worker", 2).is_some());
    }

    #[test]
    fn non_lifecycle_kinds_are_always_allowed() {
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::RunFailed, None, None),
        ]);
        for kind in [
            EventKind::CommandIssued,
            EventKind::RunResumed,
            EventKind::NodeStopped,
            EventKind::RunHalted,
        ] {
            let verdict = validate_transition(Some(&state), &ev(kind, Some("worker"), Some(1)));
            assert_eq!(verdict, Verdict::Allow);
        }
    }

    /// ADR-0086: two completions racing to end a Run write one `RunCompleted`.
    #[test]
    fn a_second_run_completed_is_a_no_op() {
        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::RunCompleted, None, None),
        ]);
        let verdict = validate_transition(Some(&state), &ev(EventKind::RunCompleted, None, None));
        assert!(matches!(verdict, Verdict::NoOp { .. }), "{verdict:?}");
        let running = state_from(&[ev(EventKind::RunStarted, None, None)]);
        assert_eq!(
            validate_transition(Some(&running), &ev(EventKind::RunCompleted, None, None)),
            Verdict::Allow
        );
    }

    #[test]
    fn a_run_that_is_paused_or_over_is_not_completed() {
        for (kind, status) in [
            (EventKind::RunHalted, "Halted"),
            (EventKind::RunFailed, "Failed"),
            (EventKind::RunSkipped, "Skipped"),
            (EventKind::RunArchived, "Archived"),
            (EventKind::RunPaused, "Paused"),
        ] {
            let state = state_from(&[ev(EventKind::RunStarted, None, None), ev(kind, None, None)]);
            let verdict =
                validate_transition(Some(&state), &ev(EventKind::RunCompleted, None, None));
            assert_reject(
                verdict,
                &format!("run run-1 is {status}: cannot complete it"),
            );
        }
    }

    /// The Run awaiting its user, on this machine reason if any.
    fn awaiting(reason_code: Option<&str>) -> RunState {
        let mut park = ev(EventKind::RunInterrupted, None, None);
        park.payload = reason_code.map(|code| serde_json::json!({ "reason_code": code }));
        state_from(&[ev(EventKind::RunStarted, None, None), park])
    }

    #[test]
    fn a_run_its_routing_parked_is_not_completed() {
        for code in [
            "unrouted",
            "region_exhausted",
            "region_ended_unrouted",
            "region_budget_exhausted",
        ] {
            let verdict = validate_transition(
                Some(&awaiting(Some(code))),
                &ev(EventKind::RunCompleted, None, None),
            );
            assert_reject(verdict, code);
        }
    }

    #[test]
    fn a_run_awaiting_its_user_for_another_reason_may_be_completed() {
        for code in [None, Some("session_died")] {
            let state = awaiting(code);
            assert_eq!(state.status, RunStatus::AwaitingUser);
            let completed = ev(EventKind::RunCompleted, None, None);
            assert_eq!(
                validate_transition(Some(&state), &completed),
                Verdict::Allow,
                "{code:?}"
            );
        }
    }

    #[test]
    fn missing_state_is_allowed() {
        let verdict =
            validate_transition(None, &ev(EventKind::NodeStarted, Some("worker"), Some(1)));
        assert_eq!(verdict, Verdict::Allow);
    }

    #[test]
    fn each_refusal_carries_its_typed_reject_reason() {
        // Driven through the real guard: an edit that keeps the prose but swaps
        // the variant fails here, where `assert_reject` would still pass.

        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(2)),
        ]);
        assert!(matches!(
            validate_transition(
                Some(&state),
                &ev(EventKind::NodeStarted, Some("worker"), Some(3))
            ),
            Verdict::Reject {
                reason: RejectReason::ConcurrentIterationLive {
                    live_iter: 2,
                    iter: 3,
                    ..
                }
            }
        ));

        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::RunFailed, None, None),
        ]);
        assert!(matches!(
            validate_transition(
                Some(&state),
                &ev(EventKind::NodeStarted, Some("worker"), Some(1))
            ),
            Verdict::Reject {
                reason: RejectReason::RunNotLive {
                    kind: EventKind::NodeStarted,
                    ..
                }
            }
        ));

        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
            ev(EventKind::RunFailed, None, None),
        ]);
        assert!(matches!(
            validate_transition(
                Some(&state),
                &ev(EventKind::NodeCompleted, Some("worker"), Some(1))
            ),
            Verdict::Reject {
                reason: RejectReason::RunNotLive {
                    kind: EventKind::NodeCompleted,
                    ..
                }
            }
        ));

        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
            ev(EventKind::NodeCompleted, Some("worker"), Some(1)),
        ]);
        assert!(matches!(
            validate_transition(
                Some(&state),
                &ev(EventKind::NodeStarted, Some("worker"), Some(1))
            ),
            Verdict::Reject {
                reason: RejectReason::IterationAlreadyCompleted { .. }
            }
        ));

        let state = state_from(&[
            ev(EventKind::RunStarted, None, None),
            ev(EventKind::NodeStarted, Some("worker"), Some(1)),
            ev(EventKind::NodeStopped, Some("worker"), Some(1)),
        ]);
        assert!(matches!(
            validate_transition(
                Some(&state),
                &ev(EventKind::NodeCompleted, Some("worker"), Some(1))
            ),
            Verdict::Reject {
                reason: RejectReason::IterationNotCompletable {
                    status: NodeStatus::Stopped,
                    ..
                }
            }
        ));

        let state = state_from(&[ev(EventKind::RunStarted, None, None)]);
        assert!(matches!(
            validate_transition(
                Some(&state),
                &ev(EventKind::NodeCompleted, Some("ghost"), Some(1))
            ),
            Verdict::Reject {
                reason: RejectReason::IterationNeverStarted { .. }
            }
        ));

        let state = state_from(&[ev(EventKind::RunStarted, None, None)]);
        assert!(matches!(
            validate_transition(Some(&state), &ev(EventKind::NodeStarted, None, Some(1))),
            Verdict::Reject {
                reason: RejectReason::MissingNodeId {
                    kind: EventKind::NodeStarted
                }
            }
        ));
    }

    /// Wildcard-free `match` on purpose: adding a `RejectReason` variant without
    /// sampling it here must stop compiling.
    fn every_reject_reason() -> Vec<RejectReason> {
        let all = vec![
            RejectReason::MissingNodeId {
                kind: EventKind::NodeCompleted,
            },
            RejectReason::RunNotLive {
                run_id: "run-1".into(),
                status: RunStatus::Failed,
                node_id: "worker".into(),
                iter: 1,
                kind: EventKind::NodeCompleted,
            },
            RejectReason::ConcurrentIterationLive {
                node_id: "worker".into(),
                live_iter: 2,
                iter: 3,
            },
            RejectReason::IterationAlreadyCompleted {
                node_id: "worker".into(),
                iter: 1,
            },
            RejectReason::IterationNotCompletable {
                node_id: "worker".into(),
                iter: 1,
                status: NodeStatus::Stopped,
            },
            RejectReason::IterationNeverStarted {
                node_id: "worker".into(),
                iter: 1,
            },
            RejectReason::NodeWaiting {
                node_id: "worker".into(),
                iter: 1,
            },
            RejectReason::RunParkedByRouting {
                run_id: "run-1".into(),
                reason_code: "unrouted".into(),
            },
        ];

        let mut seen = std::collections::BTreeSet::new();
        for r in &all {
            let key = match r {
                RejectReason::MissingNodeId { .. } => "MissingNodeId",
                RejectReason::RunNotLive { .. } => "RunNotLive",
                RejectReason::ConcurrentIterationLive { .. } => "ConcurrentIterationLive",
                RejectReason::IterationAlreadyCompleted { .. } => "IterationAlreadyCompleted",
                RejectReason::IterationNotCompletable { .. } => "IterationNotCompletable",
                RejectReason::IterationNeverStarted { .. } => "IterationNeverStarted",
                RejectReason::NodeWaiting { .. } => "NodeWaiting",
                RejectReason::RunParkedByRouting { .. } => "RunParkedByRouting",
            };
            seen.insert(key);
        }
        assert_eq!(
            seen.len(),
            all.len(),
            "every_reject_reason() must hold exactly one sample per variant"
        );
        all
    }

    #[test]
    fn every_reject_reason_display_is_byte_identical_to_pre_515_prose() {
        // Wire neutrality: an em-dash flipped to a hyphen, a lost `{:?}` or a
        // reordered clause each fails here.
        let cases: Vec<(RejectReason, &str)> = vec![
            (
                RejectReason::ConcurrentIterationLive {
                    node_id: "worker".into(),
                    live_iter: 2,
                    iter: 3,
                },
                "node worker iter 2 is still live: refusing concurrent iter 3",
            ),
            (
                RejectReason::RunNotLive {
                    run_id: "run-1".into(),
                    status: RunStatus::Failed,
                    node_id: "worker".into(),
                    iter: 1,
                    kind: EventKind::NodeCompleted,
                },
                "run run-1 is Failed: cannot complete node worker iter 1 — resume the run first",
            ),
            (
                RejectReason::RunNotLive {
                    run_id: "run-1".into(),
                    status: RunStatus::Failed,
                    node_id: "worker".into(),
                    iter: 1,
                    kind: EventKind::NodeStarted,
                },
                "run run-1 is Failed: no scheduling on a non-running run — resume the run first",
            ),
            (
                RejectReason::IterationNotCompletable {
                    node_id: "worker".into(),
                    iter: 1,
                    status: NodeStatus::Stopped,
                },
                "node worker iter 1 is Stopped: cannot complete",
            ),
            (
                RejectReason::IterationNeverStarted {
                    node_id: "worker".into(),
                    iter: 1,
                },
                "node worker iter 1 was never started (no node_started event): cannot complete",
            ),
            (
                RejectReason::IterationAlreadyCompleted {
                    node_id: "worker".into(),
                    iter: 1,
                },
                "node worker iter 1 already completed: refusing to re-run it",
            ),
            (
                RejectReason::MissingNodeId {
                    kind: EventKind::NodeCompleted,
                },
                "completion event without node_id",
            ),
            (
                RejectReason::MissingNodeId {
                    kind: EventKind::NodeStarted,
                },
                "start event without node_id",
            ),
            (
                RejectReason::NodeWaiting {
                    node_id: "worker".into(),
                    iter: 1,
                },
                "node worker iter 1 is waiting for a session slot: it holds no session, so an \
                 agent cannot complete it; a person or the Pipeline Manager can mark it done",
            ),
            (
                RejectReason::MissingNodeId {
                    kind: EventKind::NodeFailed,
                },
                "fail event without node_id",
            ),
            (
                RejectReason::MissingNodeId {
                    kind: EventKind::NodeStale,
                },
                "stale event without node_id",
            ),
        ];
        for (reason, want) in cases {
            assert_eq!(reason.to_string(), want);
        }
        assert_eq!(every_reject_reason().len(), 8);
    }
}
