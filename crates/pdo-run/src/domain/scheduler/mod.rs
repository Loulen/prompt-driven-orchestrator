//! The scheduler's evaluators (ADR-0009, layer 1): pure functions from a
//! pipeline and a Run's state to the [`SchedulerAction`]s that advance it. The
//! application's interpreter executes those actions; nothing here does I/O.
//!
//! - [`edges`]: what a completed node's outgoing edges ask for.
//! - [`regions`], [`loops`], [`collections`]: the loop regions, the legacy
//!   `loop` node, the collection fan-out and its barrier.
//! - [`diagnostics`]: why a convergence went `unrouted`.
//! - [`liveness`]: the nodes the Run can no longer reach.
//! - [`end_wait`]: the end of a Run whose started nodes are still alive
//!   (ADR-0086).
//! - [`dispatcher`]: the nodes ready to spawn, and the ones the session cap
//!   holds `waiting`.

#[cfg(test)]
mod collection_end_tests;
mod collections;
mod diagnostics;
pub mod dispatcher;
mod edges;
mod end_wait;
#[cfg(test)]
mod forced_end_tests;
mod forward;
mod liveness;
#[cfg(test)]
mod loop_exit_reason_tests;
mod loops;
mod regions;
#[cfg(test)]
mod tests;

pub use collections::*;
use diagnostics::*;
pub use edges::*;
pub use end_wait::*;
use forward::*;
pub use liveness::*;
pub use loops::*;
pub use regions::*;

use std::collections::{HashMap, HashSet};

use crate::domain::condition;
use crate::domain::edge_router;
use crate::domain::graph_resolver;
use crate::domain::state::RunState;
use crate::domain::switch_router;
use pdo_pipeline::domain::pipeline::{NodeType, PipelineDef};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchedulerAction {
    Spawn {
        node_id: String,
        iter: i64,
    },
    /// A **deliberate** halt: an edge to `End` carried a `reason:`. Terminal-but-
    /// resumable (`RunHalted`) — the pipeline author's decision, not a runtime
    /// give-up.
    Halt {
        message: String,
    },
    /// An **`unrouted`** convergence (ADR-0049): the runtime cannot drive the run
    /// forward but did not fail it — it parks `AwaitingUser` (`RunInterrupted`) so
    /// a human routes it. Distinct from [`SchedulerAction::Halt`], which stays a
    /// deliberate terminal halt.
    Interrupt {
        /// Stable machine slug so the manager/UI branch on a code instead of
        /// string-matching the prose (e.g. `unrouted`, `region_exhausted`).
        reason_code: String,
        message: String,
        /// The loop region the park is about, when it is one
        /// (`region_exhausted`, `region_ended_unrouted`,
        /// `region_budget_exhausted`), so the canvas marks THAT region without
        /// parsing the prose.
        region_id: Option<String>,
    },
    Complete,
    SwitchRouted {
        node_id: String,
        chosen_branch: String,
    },
    LoopIterStarted {
        loop_node_id: String,
        iter: i64,
        max_iter: i64,
    },
    LoopBreakReceived {
        loop_node_id: String,
    },
    LoopMaxReached {
        loop_node_id: String,
        max_iter: i64,
    },
    LoopDone {
        loop_node_id: String,
    },
    /// A `kind: collection` region resolved its `over` list and fans its entry
    /// out, one lap per item (ADR-0011). The caller deposits `items` so each lap
    /// reads its own item.
    CollectionStarted {
        region_id: String,
        entry: String,
        /// Projected into `CollectionState` so the transition guard can recognise
        /// a parallel item lap without reading the pipeline file.
        members: Vec<String>,
        total_items: i64,
        items: Vec<serde_yaml::Value>,
    },
    /// The region's `over` list resolved empty: the barrier fires immediately.
    CollectionEmpty {
        region_id: String,
    },
    /// Every item lap completed — the collection barrier fired.
    CollectionDone {
        region_id: String,
    },
}

/// The `collection_started` event payload for a [`SchedulerAction::CollectionStarted`].
///
/// Don't inline this wire shape in the emitter: the seam test that replays the
/// fan-out would then hand-roll its own copy, drift from production, and stay
/// green while the projection broke.
///
/// Returns `None` for any other action.
pub fn collection_started_payload(action: &SchedulerAction) -> Option<serde_json::Value> {
    match action {
        SchedulerAction::CollectionStarted {
            region_id,
            entry,
            members,
            total_items,
            ..
        } => Some(serde_json::json!({
            "region_id": region_id,
            "entry": entry,
            "members": members,
            "total_items": total_items,
        })),
        _ => None,
    }
}

/// Bootstraps Loop nodes whose `in` port is fed by a Start node (or a node
/// already completed) but whose first iteration has not yet been started.
///
/// Closes the gap between [`ready_nodes`] (which deliberately skips Loop nodes —
/// they are not spawnable as tmux sessions) and [`evaluate_outgoing_edges_with_context`]
/// (which never fires when the loop is the first node downstream of `Start`,
/// because `Start` never "completes" in the scheduler's eyes).
pub fn seed_pending_loops(
    pipeline: &PipelineDef,
    run_state: &RunState,
    resolved_vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<SchedulerAction> {
    let mut actions = Vec::new();

    for loop_node in pipeline
        .nodes
        .iter()
        .filter(|n| n.node_type == NodeType::Loop)
    {
        if run_state.loop_states.contains_key(&loop_node.id) {
            continue;
        }

        let in_edges: Vec<_> = pipeline
            .edges
            .iter()
            .filter(|e| e.target.node == loop_node.id && e.target.port == "in")
            .collect();
        if in_edges.is_empty() {
            continue;
        }

        let any_satisfied = in_edges.iter().any(|edge| {
            let src = &edge.source.node;
            let is_start = pipeline
                .nodes
                .iter()
                .any(|n| n.id == *src && n.node_type == NodeType::Start);
            if is_start {
                return true;
            }
            run_state
                .nodes
                .get(src.as_str())
                .is_some_and(|ns| ns.status.is_settled_complete())
        });
        if !any_satisfied {
            continue;
        }

        actions.push(SchedulerAction::LoopIterStarted {
            loop_node_id: loop_node.id.clone(),
            iter: 1,
            max_iter: resolve_max_iter(loop_node, resolved_vars),
        });
        for edge in &pipeline.edges {
            if edge.source.node == loop_node.id && edge.source.carries("body") {
                actions.push(SchedulerAction::Spawn {
                    node_id: edge.target.node.clone(),
                    iter: 1,
                });
            }
        }
    }

    actions
}
