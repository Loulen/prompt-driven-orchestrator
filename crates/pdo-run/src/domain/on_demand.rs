//! The Nœud à la demande and the Attente des nœuds lancés (ADR-0086): the
//! rules the scheduler and the projection share.
//!
//! An on-demand node is launched by the user's ▶ only. Until then it is
//! absent from the projection, and every edge it produces is treated as
//! **absent**: it holds no downstream barrier and kills no downstream node.

use pdo_pipeline::domain::pipeline::{EdgeDef, PipelineDef};

use crate::domain::state::{NodeState, NodeStatus, RunState};

/// Whether `node_id` is an on-demand node the user has not launched (or whose
/// launch a Retry upstream invalidated): the runtime neither launches nor
/// skips it.
pub fn is_unlaunched(pipeline: &PipelineDef, run_state: &RunState, node_id: &str) -> bool {
    !run_state.nodes.contains_key(node_id)
        && pipeline
            .nodes
            .iter()
            .any(|n| n.id == node_id && n.on_demand)
}

/// Whether `edge` counts for its target's barrier and for its death: an edge
/// whose producer is an unlaunched on-demand node is treated as absent. Once
/// the producer is launched, its edges count like any other.
pub fn edge_counts(pipeline: &PipelineDef, run_state: &RunState, edge: &EdgeDef) -> bool {
    !is_unlaunched(pipeline, run_state, &edge.source.node)
}

/// Whether `node` holds the end of a Run that waits for its started nodes: it,
/// or one of its laps, is `running`, `waiting` or `awaiting_user`. The laps are
/// read too: a collection runs several at once, and its node reads the last
/// event of any of them.
fn holds_the_end(node: &NodeState) -> bool {
    std::iter::once(&node.status)
        .chain(node.iterations.iter().map(|lap| &lap.status))
        .any(|status| {
            matches!(
                status,
                NodeStatus::Running | NodeStatus::Waiting | NodeStatus::AwaitingUser
            )
        })
}

/// How many started nodes are still alive in this Run — what a Run that
/// waits for its started nodes waits for. An on-demand node never launched is
/// absent from the projection, so it never counts.
pub fn started_nodes_alive(run_state: &RunState) -> usize {
    run_state
        .nodes
        .values()
        .filter(|n| holds_the_end(n))
        .count()
}

/// How many started nodes a `Running` Run that waits for them (its frozen
/// « Attente des nœuds lancés ») still waits for past `End`, read off its
/// frozen snapshot (the projection has no pipeline to evaluate edge
/// conditions with): `End` is past once every edge into it that counts comes
/// from `Start` or from a settled node. An approximation, assumed: a settled
/// producer whose edge into `End` did not fire counts too — the scheduler,
/// which reads the conditions, is what ends the Run. Reads the « on demand »
/// option off the frozen snapshot, where the scheduler reads the Run's
/// pipeline: an « Edit for this run » of either option moves the banner only
/// from the next Run. `None` for a Run without the option (a Run re-opened by
/// a ▶ simply runs until its node is done), while the Run is not `Running`,
/// has not reached `End`, or has no started node alive.
pub fn started_nodes_waited(run_state: &RunState) -> Option<u32> {
    if !run_state.wait_for_started_nodes
        || run_state.status != crate::domain::state::RunStatus::Running
    {
        return None;
    }
    let alive = started_nodes_alive(run_state);
    if alive == 0 {
        return None;
    }
    let def = |id: &str| run_state.node_defs.iter().find(|d| d.id == id);
    let end = run_state.node_defs.iter().find(|d| d.node_type == "end")?;
    let feeders: Vec<&str> = run_state
        .edges
        .iter()
        .filter(|e| e.target_node == end.id)
        .map(|e| e.source_node.as_str())
        .filter(|src| {
            let unlaunched_on_demand =
                def(src).is_some_and(|d| d.on_demand) && !run_state.nodes.contains_key(*src);
            !unlaunched_on_demand
        })
        .collect();
    if feeders.is_empty() {
        return None;
    }
    let past_end = feeders.iter().all(|src| {
        def(src).is_some_and(|d| d.node_type == "start")
            || run_state
                .nodes
                .get(*src)
                .is_some_and(|n| n.status.is_settled_complete() && !holds_the_end(n))
    });
    past_end.then_some(alive as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::journal;

    /// Past `End`, a Run says it waits for its started nodes when it has the option, and runs.
    #[test]
    fn who_says_it_waits_for_its_started_nodes() {
        let waited = |option: bool, then: &str| {
            let run = journal::run(&format!(
                r#"> run_started {{"wait_for_started_nodes": {option},
>   "node_defs": [{{"id": "end", "node_type": "end", "inputs": [], "outputs": []}}, {{"id": "a", "node_type": "agent", "inputs": [], "outputs": []}}],
>   "edges": [{{"source_node": "a", "source_port": "out", "target_node": "end", "target_port": "result"}}]}}
> node_started a#1
> node_started long#1
> node_completed a#1
{then}"#
            ));
            run.waiting_for_started_nodes
        };
        assert_eq!(waited(true, ""), Some(1));
        assert_eq!(waited(true, "> run_paused"), None);
        assert_eq!(waited(false, ""), None);
    }

    #[test]
    fn only_running_waiting_and_awaiting_nodes_hold_the_end() {
        for (event, holds) in [
            ("node_started n#1", 1),
            ("node_waiting n#1", 1),
            ("node_awaiting_user n#1", 1),
            ("node_completed n#1", 0),
            ("node_completed n#1 {\"skipped\": true}", 0),
            ("node_failed n#1", 0),
            ("node_stopped n#1", 0),
            ("node_interrupted n#1", 0),
        ] {
            let run = journal::run(&format!("> run_started\n> node_started n#1\n> {event}"));
            assert_eq!(started_nodes_alive(&run), holds, "{event}");
        }
    }

    /// The node of a collection reads the last of its items to complete: it is alive as long as another
    /// one is at work, and has not reached `End` meanwhile (CORE-669).
    #[test]
    fn a_node_with_an_item_at_work_holds_the_end_whatever_it_reads() {
        let two = r#"> run_started
> collection_started {"region_id": "fan", "entry": "n", "members": ["n"], "total_items": 2}
> node_started n#1
> node_started n#2
> node_completed n#2"#;
        let run = journal::run(two);
        assert_eq!(run.nodes["n"].status, NodeStatus::Completed);
        assert_eq!(started_nodes_alive(&run), 1);
        let run = journal::run(&format!("{two}\n> node_completed n#1"));
        assert_eq!(started_nodes_alive(&run), 0);
    }
}
