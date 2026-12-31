//! A node completes (or is auto-completed), declares a wait, is released or
//! resumed.

use super::support::settled_row;
use crate::domain::event::Event;
use crate::domain::state::*;
use crate::domain::transition_guard::operator_skip;

pub(super) fn node_completion_released(state: &mut RunState, event: &Event) {
    if let Some(ref node_id) = event.node_id {
        if let Some(node) = state.nodes.get_mut(node_id) {
            let iter = event.iter.unwrap_or(node.iter);
            if iter == node.iter {
                node.status = NodeStatus::Running;
                node.awaiting = None;
            }
            if let Some(it) = node.iterations.iter_mut().find(|i| i.iter == iter) {
                it.status = NodeStatus::Running;
                it.completion_released = true;
                it.awaiting = None;
            }
        }
    }
}

/// Whether iteration `iter` of `node` is already settled: its own row says it,
/// the node's status only when it has none (a fan-out's node reads its last
/// lap to complete, not each of them).
fn iteration_settled(node: &NodeState, iter: i64) -> bool {
    match node.iterations.iter().find(|i| i.iter == iter) {
        Some(it) => it.status.is_settled_complete(),
        None => node.iter == iter && node.status.is_settled_complete(),
    }
}

/// CORE-658: the operator's skip of an iteration that ended without its result
/// (`Stopped` or `Interrupted`) reads `Skipped`, with its reason. Answers
/// whether it was one: any other completion is [`node_completed`]'s.
fn skip_ended_iteration(state: &mut RunState, node_id: &str, event: &Event) -> bool {
    let fanned_out = state.collection_states.values().any(|c| c.governs(node_id));
    let Some(node) = state.nodes.get_mut(node_id) else {
        return false;
    };
    let iter = event.iter.unwrap_or(node.iter);
    let ended =
        |status: &NodeStatus| matches!(status, NodeStatus::Stopped | NodeStatus::Interrupted);
    match node.iterations.iter_mut().find(|i| i.iter == iter) {
        Some(it) if ended(&it.status) => {
            it.status = NodeStatus::Skipped;
            it.completed_at = Some(event.ts.clone());
        }
        // Interrupted before it started: no row yet.
        None if node.iter == iter && ended(&node.status) => {
            let row = settled_row(iter, NodeStatus::Skipped, event);
            node.iterations.push(row);
        }
        _ => return false,
    }

    if fanned_out {
        // Another lap still waits for its own gesture: the node keeps saying
        // so. An interrupted one is told by `finalize`, over any other.
        if node
            .iterations
            .iter()
            .any(|i| i.status == NodeStatus::Stopped)
        {
            node.status = NodeStatus::Stopped;
            return true;
        }
    } else if iter < node.iter {
        // A newer iteration gives the node its status.
        return true;
    }
    node.status = NodeStatus::Skipped;
    node.completed_at = Some(event.ts.clone());
    node.skip_reason = payload_reason(event);
    node.pruned = false;
    node.failure_reason = None;
    node.frontmatter_violations = Vec::new();
    node.missing_outputs = Vec::new();
    true
}

fn payload_reason(event: &Event) -> Option<String> {
    let reason = event.payload.as_ref()?.get("reason")?.as_str()?;
    Some(reason.to_string())
}

pub(super) fn node_completed(state: &mut RunState, event: &Event) {
    if let Some(ref node_id) = event.node_id {
        // #600: a **skip** (`skip_node` / reachability auto-skip) can
        // complete a node that never started — that is the whole point of
        // skipping a node stuck waiting on an input that never came. Create
        // it directly as terminal, with no transient session-less `Running`
        // window for the liveness sweep to flag; it then counts as satisfied
        // for re-projection (a reopen never re-spawns it, FP #4).
        let is_skip = event
            .payload
            .as_ref()
            .and_then(|p| p.get("skipped"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        // #620: a skip reads `Skipped` on a node that has no result of its
        // own: one that never ran (the reachability auto-skip, the operator's
        // skip), or one that ended without it, skipped by the operator
        // ([`skip_ended_iteration`]). The skip of a node that started and
        // reached a decision (`pdo skip`), or that runs or failed, stays
        // `Completed`.
        // A skip of an iteration already settled is a duplicate — two sweeps
        // that pruned the same node from one snapshot, both appended: the
        // transition guard no-ops it, unless both appends raced its check. It
        // must not turn a pruned node `Completed`.
        if is_skip
            && state
                .nodes
                .get(node_id)
                .is_some_and(|n| iteration_settled(n, event.iter.unwrap_or(n.iter)))
        {
            return;
        }
        if operator_skip(event) && skip_ended_iteration(state, node_id, event) {
            return;
        }
        let never_started_skip = is_skip && !state.nodes.contains_key(node_id);
        // A never-started node the reachability sweep settled is **pruned**:
        // dead for routing (ADR-0082). The operator's skip of a never-started
        // node (`skip_node`) is not: it settles the node as if it had run.
        let pruned = never_started_skip
            && event
                .payload
                .as_ref()
                .and_then(|p| p.get("source"))
                .and_then(|v| v.as_str())
                == Some(AUTO_SKIP_UNREACHABLE_SOURCE);
        let done_status = if never_started_skip {
            NodeStatus::Skipped
        } else {
            NodeStatus::Completed
        };
        let skip_reason = never_started_skip.then(|| payload_reason(event)).flatten();
        if never_started_skip {
            let iter = event.iter.unwrap_or(1);
            // The operator's skip settles this lap in place of the kept one.
            if !pruned {
                state.invalidated.forget_from(node_id, iter);
            }
            state.nodes.insert(
                node_id.clone(),
                NodeState {
                    harness: None,
                    isolated_worktree: None,
                    skills: None,
                    missing_skills: Vec::new(),
                    skipped_skills: Vec::new(),
                    declared_env: Vec::new(),
                    agent: None,
                    cost: None,
                    node_id: node_id.clone(),
                    status: done_status.clone(),
                    iter,
                    started_at: Some(event.ts.clone()),
                    completed_at: Some(event.ts.clone()),
                    failure_reason: None,
                    skip_reason: skip_reason.clone(),
                    pruned,
                    iterations: vec![IterationInfo {
                        iter,
                        status: done_status.clone(),
                        started_at: Some(event.ts.clone()),
                        completed_at: Some(event.ts.clone()),
                        interactive: false,
                        completion_released: false,
                        waited_ms: 0,
                        open_wait_since: None,
                        awaiting: None,
                    }],
                    frontmatter_retries: 0,
                    frontmatter_violations: Vec::new(),
                    missing_outputs: Vec::new(),
                    delivery: None,
                    awaiting: None,
                    set_aside: false,
                },
            );
        }
        if let Some(node) = state.nodes.get_mut(node_id) {
            // CORE-527: a node marked done while `waiting` for a session slot
            // may have no iteration row yet (it never started): the
            // completion opens one, settled, so the iteration reads done.
            let was_waiting = node.status == NodeStatus::Waiting;
            node.status = done_status.clone();
            node.completed_at = Some(event.ts.clone());
            // None on a node that reads `Completed`: a lap of its fan-out may
            // have been skipped before this one completed.
            node.skip_reason = skip_reason;
            let iter = event.iter.unwrap_or(node.iter);
            if let Some(it) = node.iterations.iter_mut().find(|i| i.iter == iter) {
                it.status = done_status.clone();
                it.completed_at = Some(event.ts.clone());
            } else if was_waiting && iter == node.iter {
                let row = settled_row(iter, done_status.clone(), event);
                node.iterations.push(row);
            }
        }
    }
}

pub(super) fn node_awaiting_user(state: &mut RunState, event: &Event) {
    if let Some(ref node_id) = event.node_id {
        let is_item = event.iter.is_some_and(|i| state.is_open_item(node_id, i));
        if let Some(node) = state.nodes.get_mut(node_id) {
            node.status = NodeStatus::AwaitingUser;
            let iter = event.iter.unwrap_or(node.iter);
            if let Some(it) = node.iterations.iter_mut().find(|i| i.iter == iter) {
                it.status = NodeStatus::AwaitingUser;
            }
            // #588: the declared wait's cause and message. A legacy
            // payload-less event (pre-#588 spawn wait) reads as
            // `declared` without a message; the binding marker
            // (ADR-0064) keeps its `reason` slug as the cause.
            let payload = event.payload.as_ref();
            let cause = payload
                .and_then(|p| p.get("cause").or_else(|| p.get("reason")))
                .and_then(|v| v.as_str())
                .unwrap_or(AWAITING_CAUSE_DECLARED)
                .to_string();
            let message = payload
                .and_then(|p| p.get("message"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string);
            // CORE-400: a harness's dialog carries its words.
            let dialog = payload
                .and_then(|p| p.get("dialog"))
                .and_then(|d| serde_json::from_value::<AwaitingDialog>(d.clone()).ok());
            // CORE-367: the answers the wait proposes, gone with the wait.
            let options: Vec<String> = payload
                .and_then(|p| p.get("options"))
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|o| o.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let multi = !options.is_empty()
                && payload
                    .and_then(|p| p.get("multi"))
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
            let secret = payload
                .and_then(|p| p.get("secret"))
                .and_then(|v| v.as_str())
                .map(str::to_string);
            let wait = AwaitingInfo {
                cause,
                message,
                since: event.ts.clone(),
                child_run_id: None,
                dialog,
                options,
                multi,
                secret,
                item: None,
                others_waiting: None,
            };
            if is_item {
                node.item_asks(iter, &wait);
            }
            node.awaiting = Some(wait);
        }
    }
}

pub(super) fn node_resumed(state: &mut RunState, event: &Event) {
    // #588 / ADR-0069: a human keystroke lifted the wait. Only a node
    // that IS awaiting on its current iteration moves; anything else
    // (a stale resume racing a completion) is a no-op on projection.
    if let Some(ref node_id) = event.node_id {
        if let Some(node) = state.nodes.get_mut(node_id) {
            let iter = event.iter.unwrap_or(node.iter);
            if let Some(it) = node.iterations.iter_mut().find(|i| i.iter == iter) {
                if it.status == NodeStatus::AwaitingUser {
                    it.status = NodeStatus::Running;
                    it.awaiting = None;
                }
            }
            if iter == node.iter && node.status == NodeStatus::AwaitingUser {
                node.status = NodeStatus::Running;
                node.awaiting = None;
            }
        }
    }
}
