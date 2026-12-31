//! A node fails, is interrupted, stopped (alone or with its Run, archived),
//! goes stale, is invalidated, retries its frontmatter, or delivers onto the
//! Run's branch.

use super::support::settled_row;
use crate::domain::event::{Event, RESET_NODES};
use crate::domain::state::*;

pub(super) fn node_failed(state: &mut RunState, event: &Event) {
    if let Some(ref node_id) = event.node_id {
        if let Some(node) = state.nodes.get_mut(node_id) {
            let iter = event.iter.unwrap_or(node.iter);
            // Node-level status derives from the LATEST iteration:
            // failing an older iter (e.g. kill_node on a stale
            // iter, #196 via #212) must not mislabel a node whose
            // newer iteration is still live.
            if iter >= node.iter {
                node.status = NodeStatus::Failed;
                node.completed_at = Some(event.ts.clone());
                if let Some(ref payload) = event.payload {
                    node.failure_reason = payload
                        .get("reason")
                        .and_then(|v| v.as_str())
                        .map(String::from);
                    // Read BOTH shapes of the validation evidence: the
                    // after-retry branch puts `violations` at the top level,
                    // the `script` fail-fast branch nests them under `detail`.
                    // Don't flatten the producer — the nesting is what keeps a
                    // fail-fast audit trail distinguishable from an after-retry
                    // one (ADR-0035 §5).
                    //
                    // Collision-checked: the only other payload carrying
                    // `detail` is `MergeConflictDetected`, which routes to
                    // `apply_merge_event` and never reaches this arm.
                    let detail = payload.get("detail");
                    if let Some(arr) = payload
                        .get("violations")
                        .or_else(|| detail.and_then(|d| d.get("violations")))
                        .and_then(|v| v.as_array())
                    {
                        node.frontmatter_violations = arr.clone();
                    }
                    if let Some(arr) = payload
                        .get("missing")
                        .or_else(|| detail.and_then(|d| d.get("missing")))
                        .and_then(|v| v.as_array())
                    {
                        node.missing_outputs = arr
                            .iter()
                            .filter_map(|v| v.as_str().map(String::from))
                            .collect();
                    }
                }
            }
            if let Some(it) = node.iterations.iter_mut().find(|i| i.iter == iter) {
                it.status = NodeStatus::Failed;
                it.completed_at = Some(event.ts.clone());
            }
        }
    }
}

pub(super) fn node_interrupted(state: &mut RunState, event: &Event) {
    // An infra incident (ADR-0049). Unlike `NodeFailed` this must be
    // visible even when the spawn aborted BEFORE `NodeStarted` opened an
    // iteration (ADR-0050 §1: a spawn abort names its node), so the node
    // is materialised if absent — with no iteration row, which is the
    // honest shape of "the session never started".
    if let Some(ref node_id) = event.node_id {
        let iter = event.iter.unwrap_or(1);
        let reason = event
            .payload
            .as_ref()
            .and_then(|p| p.get("reason"))
            .and_then(|v| v.as_str())
            .map(String::from);
        let node = state
            .nodes
            .entry(node_id.clone())
            .or_insert_with(|| NodeState {
                harness: None,
                isolated_worktree: None,
                skills: None,
                missing_skills: Vec::new(),
                skipped_skills: Vec::new(),
                declared_env: Vec::new(),
                agent: None,
                cost: None,
                node_id: node_id.clone(),
                status: NodeStatus::Interrupted,
                iter,
                started_at: None,
                completed_at: None,
                failure_reason: None,
                skip_reason: None,
                pruned: false,
                iterations: Vec::new(),
                frontmatter_retries: 0,
                frontmatter_violations: Vec::new(),
                missing_outputs: Vec::new(),
                delivery: None,
                awaiting: None,
                set_aside: false,
            });
        // Node-level status derives from the LATEST iteration, mirroring
        // the `NodeFailed` #196/#212 guard: interrupting an older iter
        // must not mislabel a node whose newer iteration is still live.
        if iter >= node.iter {
            node.status = NodeStatus::Interrupted;
            node.iter = iter;
            node.failure_reason = reason;
            // Not a green completion: leave `completed_at` untouched.
            // Carry the same validation evidence a `NodeFailed` would
            // (#490): an output-validation interrupt should render the red
            // banner with the missing ports / frontmatter violations, not
            // an empty list. Both shapes read, exactly like `NodeFailed`.
            if let Some(ref payload) = event.payload {
                let detail = payload.get("detail");
                if let Some(arr) = payload
                    .get("violations")
                    .or_else(|| detail.and_then(|d| d.get("violations")))
                    .and_then(|v| v.as_array())
                {
                    node.frontmatter_violations = arr.clone();
                }
                if let Some(arr) = payload
                    .get("missing")
                    .or_else(|| detail.and_then(|d| d.get("missing")))
                    .and_then(|v| v.as_array())
                {
                    node.missing_outputs = arr
                        .iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect();
                }
            }
        }
        if let Some(it) = node.iterations.iter_mut().find(|i| i.iter == iter) {
            it.status = NodeStatus::Interrupted;
        }
    }
}

pub(super) fn node_stopped(state: &mut RunState, event: &Event) {
    if let Some(ref node_id) = event.node_id {
        if let Some(node) = state.nodes.get_mut(node_id) {
            node.status = NodeStatus::Stopped;
            node.completed_at = Some(event.ts.clone());
            if let Some(ref payload) = event.payload {
                node.failure_reason = payload
                    .get("reason")
                    .and_then(|v| v.as_str())
                    .map(String::from);
            }
            let iter = event.iter.unwrap_or(node.iter);
            if let Some(it) = node.iterations.iter_mut().find(|i| i.iter == iter) {
                it.status = NodeStatus::Stopped;
                it.completed_at = Some(event.ts.clone());
            }
        }
    }
}

/// Why a node reads stopped once its Run is archived.
const ARCHIVED_BEFORE_ITS_END: &str = "the Run was archived before this node ended";

/// Every other end of a Run records the stop of what is still at work in it;
/// its archive kills the sessions and records `event` alone. What ran, waited
/// for someone or for a session slot stops there. A node that says how it
/// ended keeps it, an interrupted one its incident.
pub(super) fn stopped_by_archive(state: &mut RunState, event: &Event) {
    for node in state.nodes.values_mut() {
        // A lap that waits for its slot may have no row yet: without one the
        // node would read its previous lap.
        let waits_for = (node.status == NodeStatus::Waiting).then_some(node.iter);
        if let Some(iter) = waits_for.filter(|i| !node.iterations.iter().any(|l| l.iter == *i)) {
            let row = settled_row(iter, NodeStatus::Stopped, event);
            node.iterations.push(row);
        }
        for lap in &mut node.iterations {
            if lap.status.can_progress() {
                lap.status = NodeStatus::Stopped;
                lap.completed_at = Some(event.ts.clone());
            }
        }
        if node.status.can_progress() {
            node.status = NodeStatus::Stopped;
            node.completed_at = Some(event.ts.clone());
            node.failure_reason = Some(ARCHIVED_BEFORE_ITS_END.to_string());
        }
    }
}

pub(super) fn node_stale(state: &mut RunState, event: &Event) {
    if let Some(ref node_id) = event.node_id {
        if let Some(node) = state.nodes.get_mut(node_id) {
            node.status = NodeStatus::Stale;
            let iter = event.iter.unwrap_or(node.iter);
            if let Some(it) = node.iterations.iter_mut().find(|i| i.iter == iter) {
                it.status = NodeStatus::Stale;
            }
        }
    }
}

/// A reset node leaves the state: the scheduler reads it as not run. With
/// `from_lap` (a Retry inside a bounded loop, CORE-643), the laps it completed
/// before that one stay readable; without it, none does. With `lap` (a Retry
/// in a collection, CORE-644), that item alone leaves it. With `collection` (a
/// Retry before the collection this node is the entry of, CORE-722), that
/// region reads as never entered: the next list is played whole.
pub(super) fn node_invalidated(state: &mut RunState, event: &Event) {
    let Some(node_id) = event.node_id.as_deref() else {
        return;
    };
    if event.gives_back_a_start() {
        // Not a reset: no session of it ever opened.
        if let Some(node) = state.nodes.remove(node_id) {
            let given_back = node.iterations.len() as u64;
            state.sessions_spawned = state.sessions_spawned.saturating_sub(given_back);
        }
        return;
    }
    let field = |key: &str| event.payload.as_ref()?.get(key);
    if let Some(region_id) = field("collection").and_then(|v| v.as_str()) {
        state.collection_states.remove(region_id);
    }
    let lap_of = |key: &str| field(key)?.as_i64();
    if let Some(item) = lap_of("lap") {
        state.reset_item(node_id, item);
        return;
    }
    let from_lap = lap_of("from_lap");
    let removed = state.nodes.remove(node_id);
    if removed.is_some() || state.invalidated.contains(node_id) {
        state.invalidated.insert(node_id.to_string());
    }
    match from_lap {
        Some(lap) => {
            if let Some(node) = &removed {
                state.invalidated.keep(node);
            }
            state.invalidated.forget_from(node_id, lap);
        }
        None => state.invalidated.forget(node_id),
    }
}

/// Take back the skips `payload` lists ([`RESET_NODES`]), all in one step
/// (CORE-688). Not a node launched since its writer read the Run.
pub(super) fn skips_taken_back(state: &mut RunState, payload: &serde_json::Value) {
    for node_id in payload[RESET_NODES].as_array().into_iter().flatten() {
        if let Some(node_id) = node_id.as_str().filter(|id| state.is_pruned(id)) {
            node_unskipped(state, node_id);
        }
    }
}

/// Take back the skip of `node_id`, a branch not taken: it may run again. The
/// laps a Retry kept readable before that skip stay so (CORE-643).
pub(super) fn node_unskipped(state: &mut RunState, node_id: &str) {
    if state.nodes.remove(node_id).is_some() {
        state.invalidated.insert(node_id.to_string());
    }
}

pub(super) fn frontmatter_retry_pending(state: &mut RunState, event: &Event) {
    if let Some(ref node_id) = event.node_id {
        if let Some(node) = state.nodes.get_mut(node_id) {
            node.frontmatter_retries += 1;
        }
    }
}

/// #654 / ADR-0060: what the delivery put on the Run's branch. Read from
/// the payload rather than re-derived, because the tips are the only trace
/// of a non-isolated NodeRun's contribution — it owns no branch to diff.
/// The last delivery for the node wins: a re-run of the same node delivers
/// again, and the diff must show the latest one.
pub(super) fn node_delivered(state: &mut RunState, event: &Event) {
    if let (Some(node_id), Some(payload)) = (&event.node_id, &event.payload) {
        if let Some(node) = state.nodes.get_mut(node_id) {
            if let (Some(before), Some(after)) = (
                payload.get("before").and_then(|v| v.as_str()),
                payload.get("after").and_then(|v| v.as_str()),
            ) {
                node.delivery = Some(NodeDelivery {
                    before: before.to_string(),
                    after: after.to_string(),
                });
            }
        }
    }
}
