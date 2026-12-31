//! What a Retry resets: one answer for the Retry ([`super::retry_node`]) and
//! for its preview ([`super::retry_preview`]), so that the confirmation never
//! promises less than the Retry does.

use std::collections::BTreeSet;

use pdo_pipeline::domain::pipeline::PipelineDef;

use crate::application::scheduler::frontmatter::resolve_run_variables;
use crate::domain::event::Event;
use crate::domain::lap_reset::{LapReset, LapScope};
use crate::domain::loop_region::ReplayedCollection;
use crate::domain::loop_relap::{self, RelapPlan};
use crate::domain::state::RunState;
use crate::domain::{graph_resolver, loop_region};

/// One lap of a node that holds a session.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(super) struct HeldSession {
    pub node_id: String,
    pub iter: i64,
}

/// What the Retry of one node resets.
pub(super) struct RetryReset {
    /// The nodes invalidated after the retried one, sorted. The walk skips the
    /// re-entry edges of the bounded regions: it resets a lap's forward slice,
    /// never an earlier member of the same lap.
    pub downstream: Vec<String>,
    /// The bounded loops of the downstream go on at their next lap, their files
    /// kept (CORE-681, `loop_relap`).
    pub relap: RelapPlan,
    /// The laps reset in the loop of the retried node: its own and the later
    /// ones (CORE-643), or its item alone (CORE-644). `None`: every node is
    /// reset whole.
    pub lap: Option<LapReset>,
    /// The collections of the downstream, played again from item 1 (CORE-722).
    pub collections: Vec<ReplayedCollection>,
    /// The sessions the Retry ends: every lap that holds one, of the retried
    /// node and of the nodes reset with it, but the items the Retry keeps. Read
    /// lap by lap: the laps of a collection work side by side, and the node's
    /// own status and `iter` tell one of them only.
    pub sessions: Vec<HeldSession>,
}

impl RetryReset {
    /// The reset of the Retry of `node_id`, on `lap`
    /// ([`crate::domain::retry_target::RetryTarget`]). Taken by the caller: the
    /// re-open a Retry embeds drops an interrupted node, lap included.
    pub fn of(
        pipeline: &PipelineDef,
        run_state: &RunState,
        events: &[Event],
        node_id: &str,
        lap: i64,
    ) -> Self {
        let excluded_edges = loop_region::bounded_reentry_edges(pipeline);
        let mut downstream: Vec<String> =
            graph_resolver::downstream_subgraph_excluding(pipeline, node_id, &excluded_edges)
                .into_iter()
                .collect();
        downstream.sort();
        let relap = loop_relap::plan(
            pipeline,
            run_state,
            events,
            node_id,
            &downstream,
            &resolve_run_variables(pipeline, events),
        );
        let lap = LapReset::of(pipeline, node_id, lap, &downstream);
        let collections = loop_region::replayed_collections(pipeline, node_id, &downstream);
        let reset: BTreeSet<&str> = std::iter::once(node_id)
            .chain(downstream.iter().map(String::as_str))
            .chain(relap.keep_artifacts.iter().map(String::as_str))
            .collect();
        let sessions = reset
            .into_iter()
            .filter_map(|id| run_state.nodes.get(id).map(|node| (id, node)))
            .flat_map(|(id, node)| {
                let kept_item = |iter: i64| match lap.as_ref().and_then(|l| l.scope_of(id)) {
                    Some(LapScope::Only(item)) => iter != item,
                    _ => false,
                };
                let held = node.iterations.iter().filter(|l| l.status.holds_session());
                held.filter(move |l| !kept_item(l.iter))
                    .map(move |lap| HeldSession {
                        node_id: id.to_string(),
                        iter: lap.iter,
                    })
            })
            .collect();
        Self {
            downstream,
            relap,
            lap,
            collections,
            sessions,
        }
    }
}
