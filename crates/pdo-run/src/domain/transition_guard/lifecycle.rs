//! The check of each node lifecycle event: a completion, a start, a failure,
//! an interrupt, a stale mark. And of the completion of the Run.

use super::*;
use crate::domain::event::SOURCE_SPAWN;

pub(super) fn validate_completion(state: &RunState, event: &Event) -> Verdict {
    let Some(node_id) = event.node_id.as_deref() else {
        return Verdict::reject(RejectReason::MissingNodeId {
            kind: event.kind.clone(),
        });
    };
    let iter = event.iter.unwrap_or(1);

    // Before the status of the Run: the completion that ends a Run makes its
    // own duplicate land on a finished one, and refusing it would tell the
    // agent that its completed node failed (ADR-0035 §4).
    if let Some(reason) = duplicate_completion(state, node_id, iter) {
        return Verdict::noop(reason);
    }
    if !run_accepts_completion(&state.status) {
        return Verdict::reject(RejectReason::RunNotLive {
            run_id: state.run_id.clone(),
            status: state.status.clone(),
            node_id: node_id.to_string(),
            iter,
            kind: event.kind.clone(),
        });
    }

    // CORE-527: a `waiting` node holds no session. Only a person or the
    // Manager completes it — with or without the iteration row a throttled
    // Restart left `running`.
    if node_waiting(state, node_id, iter) {
        return if operator_completion(event) {
            Verdict::Allow
        } else {
            Verdict::reject(RejectReason::NodeWaiting {
                node_id: node_id.to_string(),
                iter,
            })
        };
    }
    match iteration_status(state, node_id, iter) {
        Some(NodeStatus::Running) | Some(NodeStatus::AwaitingUser) | Some(NodeStatus::Failed) => {
            Verdict::Allow
        }
        // CORE-658: the operator gives up on the result of a node that ended
        // without one; the Run goes on, whatever its other nodes do. Nobody
        // else: the late `pdo complete` of a stopped agent settles nothing.
        Some(NodeStatus::Stopped | NodeStatus::Interrupted) if operator_skip(event) => {
            Verdict::Allow
        }
        Some(other) => Verdict::reject(RejectReason::IterationNotCompletable {
            node_id: node_id.to_string(),
            iter,
            status: other,
        }),
        None => {
            // A skip legitimately completes a node that never started — it marks
            // a node stuck on an unreachable input satisfied so the run does not
            // hang. Any other never-started completion stays a reject.
            if is_skip_completion(event) {
                Verdict::Allow
            } else {
                Verdict::reject(RejectReason::IterationNeverStarted {
                    node_id: node_id.to_string(),
                    iter,
                })
            }
        }
    }
}

/// Why `(node_id, iter)` cannot complete on the Run **as found**, for a refusal
/// decided on the preview of its reopening: that preview drops the `Stopped` and
/// `Interrupted` nodes, so it reads them as never started (CORE-723). `None` when
/// the iteration has no row there either: it really never started.
pub fn reason_as_found(as_found: &RunState, node_id: &str, iter: i64) -> Option<RejectReason> {
    let status = iteration_status(as_found, node_id, iter)?;
    Some(RejectReason::IterationNotCompletable {
        node_id: node_id.to_string(),
        iter,
        status,
    })
}

/// True for the `skipped: true` marker of a local skip or a reachability
/// auto-skip. Such a completion is allowed even for a node that never started.
fn is_skip_completion(event: &Event) -> bool {
    event
        .payload
        .as_ref()
        .and_then(|p| p.get("skipped"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

pub(super) fn validate_start(state: &RunState, event: &Event) -> Verdict {
    let Some(node_id) = event.node_id.as_deref() else {
        return Verdict::reject(RejectReason::MissingNodeId {
            kind: event.kind.clone(),
        });
    };
    let iter = event.iter.unwrap_or(1);

    if !run_accepts_lifecycle(&state.status) {
        return Verdict::reject(RejectReason::RunNotLive {
            run_id: state.run_id.clone(),
            status: state.status.clone(),
            node_id: node_id.to_string(),
            iter,
            kind: event.kind.clone(),
        });
    }

    if let Some(live_iter) = live_iteration(state, node_id) {
        // Item laps of an open collection region run in parallel — a live sibling
        // lap is the intended shape, not a concurrency violation.
        if live_iter != iter && !is_open_collection_lap(state, node_id, iter) {
            return Verdict::reject(RejectReason::ConcurrentIterationLive {
                node_id: node_id.to_string(),
                live_iter,
                iter,
            });
        }
        // Same iter: legal restart/promotion of the live iteration.
    }

    // A `Skipped` iter is settled like a `Completed` one — never re-spawn it.
    if matches!(
        iteration_status(state, node_id, iter),
        Some(NodeStatus::Completed) | Some(NodeStatus::Skipped)
    ) {
        return Verdict::reject(RejectReason::IterationAlreadyCompleted {
            node_id: node_id.to_string(),
            iter,
        });
    }

    Verdict::Allow
}

/// Validate a `NodeFailed` emitted by the liveness sweep or boot recovery.
///
/// These detectors snapshot the run, decide, then emit, so the iteration may have
/// reached a terminal state organically in between. Drop the late failure as a
/// no-op rather than overwriting a completed/failed/stopped/stale iteration.
pub(super) fn validate_fail(state: &RunState, event: &Event) -> Verdict {
    let Some(node_id) = event.node_id.as_deref() else {
        return Verdict::reject(RejectReason::MissingNodeId {
            kind: event.kind.clone(),
        });
    };
    let iter = event.iter.unwrap_or(1);

    match iteration_status(state, node_id, iter) {
        Some(NodeStatus::Completed)
        | Some(NodeStatus::Skipped)
        | Some(NodeStatus::Failed)
        | Some(NodeStatus::Stopped)
        | Some(NodeStatus::Stale) => Verdict::noop(format!(
            "node {node_id} iter {iter} is already terminal: failure ignored"
        )),
        None => Verdict::noop(format!(
            "node {node_id} iter {iter} has no started iteration: failure ignored"
        )),
        _ => Verdict::Allow,
    }
}

/// Validate a `NodeInterrupted` — an infra incident on a node (ADR-0049),
/// emitted by the liveness sweep, boot recovery, or a spawn-abort.
///
/// Two deliberate divergences from [`validate_fail`]; don't align them:
///
/// 1. A **never-started** iteration is **allowed**, not a no-op. A spawn that
///    aborts *before* `NodeStarted` (ADR-0050 §1) still names its node, and the
///    projection must materialise it `Interrupted` so the run parks visibly.
/// 2. The run-liveness gate is **not** applied. An interrupt arriving just after
///    a terminal event must be dropped as a duplicate rather than resurrect the
///    run — the already-terminal iteration arm below covers that.
///
/// An iteration already interrupted keeps its cause, unless a person tried to
/// start it again and the launch was given up for another one (CORE-763): that
/// one says what to fix now.
pub(super) fn validate_interrupt(state: &RunState, event: &Event) -> Verdict {
    let Some(node_id) = event.node_id.as_deref() else {
        return Verdict::reject(RejectReason::MissingNodeId {
            kind: event.kind.clone(),
        });
    };
    let iter = event.iter.unwrap_or(1);
    let node = state.nodes.get(node_id);

    match iteration_status(state, node_id, iter) {
        Some(NodeStatus::Interrupted) | None
            if node.is_some_and(|n| gives_up_for_another_cause(event, n)) =>
        {
            Verdict::Allow
        }
        Some(NodeStatus::Completed)
        | Some(NodeStatus::Skipped)
        | Some(NodeStatus::Failed)
        | Some(NodeStatus::Stopped)
        | Some(NodeStatus::Stale)
        | Some(NodeStatus::Interrupted) => Verdict::noop(format!(
            "node {node_id} iter {iter} is already terminal: interrupt ignored"
        )),
        // Never started: a fresh interrupt is allowed unless the node itself is
        // already interrupted (a re-interrupt is a no-op).
        None if node.is_some_and(|n| n.status == NodeStatus::Interrupted) => Verdict::noop(
            format!("node {node_id} is already interrupted: interrupt ignored"),
        ),
        _ => Verdict::Allow,
    }
}

/// Whether `event` gives a launch of `node` up for a cause it does not read yet.
fn gives_up_for_another_cause(event: &Event, node: &NodeState) -> bool {
    let text = |key: &str| event.payload.as_ref()?.get(key)?.as_str();
    text("source") == Some(SOURCE_SPAWN) && text("reason") != node.failure_reason.as_deref()
}

pub(super) fn validate_stale(state: &RunState, event: &Event) -> Verdict {
    let Some(node_id) = event.node_id.as_deref() else {
        return Verdict::reject(RejectReason::MissingNodeId {
            kind: event.kind.clone(),
        });
    };
    let iter = event.iter.unwrap_or(1);

    match iteration_status(state, node_id, iter) {
        Some(NodeStatus::Completed)
        | Some(NodeStatus::Skipped)
        | Some(NodeStatus::Failed)
        | Some(NodeStatus::Stopped)
        | Some(NodeStatus::Stale) => Verdict::noop(format!(
            "node {node_id} iter {iter} is already terminal: stale marker ignored"
        )),
        None => Verdict::noop(format!(
            "node {node_id} iter {iter} has no started iteration: stale marker ignored"
        )),
        _ => Verdict::Allow,
    }
}

/// Validate a `RunCompleted`: the backstop of the end written under the
/// admission lock (`scheduler::run_end`).
///
/// A second one is a no-op. On a Run that is over, paused or parked by its
/// routing it is a **reject**, not a no-op: on a no-op `append_event` answers
/// `Ok`, and what follows the end of a Run (its build caches purged, its
/// sessions stopped, its resume point deleted) would hit a live one.
pub(super) fn validate_run_completed(state: &RunState, event: &Event) -> Verdict {
    if state.status == RunStatus::Completed {
        return Verdict::noop("the run is already completed");
    }
    if !run_accepts_lifecycle(&state.status) {
        return Verdict::reject(RejectReason::RunNotLive {
            run_id: state.run_id.clone(),
            status: state.status.clone(),
            node_id: String::new(),
            iter: 0,
            kind: event.kind.clone(),
        });
    }
    if state.is_parked_by_routing() {
        return Verdict::reject(RejectReason::RunParkedByRouting {
            run_id: state.run_id.clone(),
            reason_code: state.awaiting_reason_code.clone().unwrap_or_default(),
        });
    }
    Verdict::Allow
}
