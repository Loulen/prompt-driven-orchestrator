use std::collections::HashSet;

use crate::domain::state::RunState;
use pdo_pipeline::domain::pipeline::{NodeType, PipelineDef};

/// Returns the IDs of nodes that are ready to be spawned: all upstream
/// dependencies completed, node not yet started, and not a control-flow
/// construct (Start, End, Loop, Switch).
pub fn ready_nodes(pipeline: &PipelineDef, run_state: &RunState) -> Vec<String> {
    let mut ready = Vec::new();

    for node in &pipeline.nodes {
        if matches!(
            node.node_type,
            NodeType::Start | NodeType::End | NodeType::Loop | NodeType::Switch
        ) {
            continue;
        }
        if run_state.nodes.contains_key(&node.id) {
            continue;
        }
        // ADR-0086: an on-demand node is launched by the user's ▶ only — never
        // as a root, never through an incoming edge.
        if node.on_demand {
            continue;
        }

        // A `collection` region member (ADR-0011 / #269) is spawned by the
        // region fan-out (one lap per item), never by the readiness sweep —
        // except in the degenerate case where its only external feed is Start
        // (no producer completion will ever fire the fan-out edge, so the
        // sweep spawning it plainly at iter 1 beats a silent stall).
        if let Some(region) =
            crate::domain::loop_region::collection_region_for_member(pipeline, &node.id)
        {
            let fed_by_external_producer = pipeline.edges.iter().any(|e| {
                e.target.node == node.id
                    && !region.members.contains(&e.source.node)
                    && !pipeline
                        .nodes
                        .iter()
                        .any(|n| n.id == e.source.node && n.node_type == NodeType::Start)
            });
            if fed_by_external_producer {
                continue;
            }
        }

        // A conditional edge (`when:`/`else`, ADR-0011) only fires when the
        // producer completes and the condition is evaluated — never on upstream
        // completion alone. So entry-point readiness considers ONLY unconditional
        // incoming edges. A node that *has* incoming edges but whose edges are all
        // conditional is never an entry point: it is spawned solely by the
        // producer's edge evaluation. (A node with no incoming edges at all is a
        // root and stays ready.)
        //
        // ADR-0086: an edge from an on-demand node not launched yet is absent
        // for the barrier. A node fed by such edges alone is no root: it waits
        // for them, like a node fed by a conditional edge.
        let wired = pipeline.edges.iter().any(|e| e.target.node == node.id);
        let incoming: Vec<&pdo_pipeline::domain::pipeline::EdgeDef> = pipeline
            .edges
            .iter()
            .filter(|e| e.target.node == node.id)
            .filter(|e| crate::domain::on_demand::edge_counts(pipeline, run_state, e))
            .collect();
        if wired && incoming.is_empty() {
            continue;
        }
        let unconditional_in: Vec<&&pdo_pipeline::domain::pipeline::EdgeDef> = incoming
            .iter()
            .filter(|e| e.when.is_none() && !e.is_else)
            .collect();

        if !incoming.is_empty() && unconditional_in.is_empty() {
            continue;
        }

        let upstream: HashSet<&str> = unconditional_in
            .iter()
            .map(|e| e.source.node.as_str())
            .filter(|src| {
                !pipeline
                    .nodes
                    .iter()
                    .any(|n| n.id == *src && n.node_type == NodeType::Start)
            })
            .collect();

        // ADR-0082: a node is ready once at least one of its edges fired. A
        // pruned producer fires nothing, so a node whose every unconditional
        // feeder is pruned is not ready by readiness: a live conditional edge
        // into it spawns it, or it dies and is pruned in turn.
        if !unconditional_in.is_empty()
            && unconditional_in
                .iter()
                .all(|e| run_state.is_pruned(&e.source.node))
        {
            continue;
        }

        // ADR-0082: a node is ready once EVERY incoming edge is resolved. A
        // conditional edge whose producer has not decided yet — not run, still
        // at work, or a member of a bounded loop that can still start a lap (its
        // guarded exit may fire on a later lap) — holds the node: the producer's
        // routing spawns it once it decides (the frontmatter-aware half of this
        // read is `dispatcher::hold_pending_loop_exits`). A pruned producer has decided. A
        // feedback edge (its producer downstream of the node: a loop's back-edge,
        // a self-edge) is no precondition of the node's first run.
        let conditional_undecided = incoming
            .iter()
            .filter(|e| e.when.is_some() || e.is_else)
            .map(|e| e.source.node.as_str())
            .filter(|src| *src != node.id && !reaches(pipeline, &node.id, src))
            .any(|src| conditional_source_undecided(pipeline, run_state, src));
        if conditional_undecided {
            continue;
        }

        let all_completed = upstream.iter().all(|src| {
            // A collection-region member upstream is a BARRIER input (#269):
            // it counts as completed only once the whole region is done, never
            // on a per-lap completion mid-fan-out.
            if let Some(region) =
                crate::domain::loop_region::collection_region_for_member(pipeline, src)
            {
                return run_state
                    .collection_states
                    .get(region.id.as_str())
                    .is_some_and(|cs| cs.done);
            }
            run_state
                .nodes
                .get(*src)
                .is_some_and(|n| n.status.is_settled_complete())
        });
        if all_completed {
            ready.push(node.id.clone());
        }
    }

    ready
}

/// Has the producer of a conditional edge not decided whether it fires yet?
/// Read off the projection alone: it has not settled, or it is a member of a
/// bounded region still in flight
/// ([`crate::domain::loop_region::bounded_region_in_flight`]). A FAIL lap whose
/// next lap is not in the log yet looks idle here; the sweep completes this
/// read with the producers' frontmatter
/// ([`crate::domain::scheduler::dispatcher::hold_pending_loop_exits`]).
fn conditional_source_undecided(pipeline: &PipelineDef, run_state: &RunState, src: &str) -> bool {
    if run_state.is_pruned(src) {
        return false;
    }
    let settled = run_state
        .nodes
        .get(src)
        .is_some_and(|n| n.status.is_settled_complete());
    if !settled {
        return true;
    }
    crate::domain::loop_region::bounded_region_for_member(pipeline, src).is_some_and(|region| {
        crate::domain::loop_region::bounded_region_in_flight(pipeline, region, run_state)
    })
}

/// True when a directed path of forward edges leads from `from` to `to`
/// (self-edges excluded: a node does not reach itself through its own edge).
pub(crate) fn reaches(pipeline: &PipelineDef, from: &str, to: &str) -> bool {
    let mut visited: HashSet<&str> = HashSet::new();
    let mut queue: Vec<&str> = vec![from];
    while let Some(current) = queue.pop() {
        for edge in pipeline
            .edges
            .iter()
            .filter(|e| e.source.node == current && e.target.node != current)
        {
            let next = edge.target.node.as_str();
            if next == to {
                return true;
            }
            if visited.insert(next) {
                queue.push(next);
            }
        }
    }
    false
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum BodyResolutionError {
    #[error("loop node '{0}' not found in pipeline")]
    LoopNotFound(String),
    #[error("loop '{0}' has an empty body (body port wired to nothing)")]
    EmptyBody(String),
    #[error("loop '{0}' body has no exit path back to break or done")]
    NoExitToBreakOrDone(String),
}

/// Computes the set of nodes that form the body subgraph of a Loop node. BFS
/// from the loop's "body" output port, collecting all reachable nodes until
/// hitting the loop's own break/done ports. Nested loops are treated as opaque
/// (included but their internals are not traversed).
pub fn compute_body_subgraph(
    pipeline: &PipelineDef,
    loop_node_id: &str,
) -> Result<HashSet<String>, BodyResolutionError> {
    pipeline
        .nodes
        .iter()
        .find(|n| n.id == loop_node_id && n.node_type == NodeType::Loop)
        .ok_or_else(|| BodyResolutionError::LoopNotFound(loop_node_id.to_string()))?;

    let body_targets: Vec<&str> = pipeline
        .edges
        .iter()
        .filter(|e| e.source.node == loop_node_id && e.source.carries("body"))
        .map(|e| e.target.node.as_str())
        .collect();

    if body_targets.is_empty() {
        return Err(BodyResolutionError::EmptyBody(loop_node_id.to_string()));
    }

    let mut body = HashSet::new();
    let mut queue: Vec<&str> = body_targets;

    while let Some(current) = queue.pop() {
        if current == loop_node_id {
            continue;
        }

        let is_nested_loop = pipeline
            .nodes
            .iter()
            .any(|n| n.id == current && n.node_type == NodeType::Loop);
        if is_nested_loop {
            body.insert(current.to_string());
            continue;
        }

        if !body.insert(current.to_string()) {
            continue;
        }

        for edge in &pipeline.edges {
            if edge.source.node != current {
                continue;
            }
            let target = edge.target.node.as_str();
            if target == loop_node_id {
                continue;
            }
            if !body.contains(target) {
                queue.push(target);
            }
        }
    }

    let has_exit = pipeline.edges.iter().any(|e| {
        body.contains(&e.source.node)
            && e.target.node == loop_node_id
            && (e.target.port == "break" || e.target.port == "done")
    });

    if !has_exit {
        return Err(BodyResolutionError::NoExitToBreakOrDone(
            loop_node_id.to_string(),
        ));
    }

    Ok(body)
}

/// Identifies the *entry* node of a loop region (ADR-0011 / #148): the member
/// that has an incoming edge from a node outside the region. The entry is the
/// node re-spawned once per lap.
///
/// Returns the first such member in `members` order, or `None` if no member is
/// fed from outside (a closed island — degenerate, no defined entry).
pub fn region_entry(pipeline: &PipelineDef, members: &[String]) -> Option<String> {
    let member_set: HashSet<&str> = members.iter().map(String::as_str).collect();
    members
        .iter()
        .find(|m| {
            pipeline
                .edges
                .iter()
                .any(|e| e.target.node == **m && !member_set.contains(e.source.node.as_str()))
        })
        .cloned()
}

/// Returns the set of all nodes transitively reachable from `node_id` by
/// following outgoing edges. The starting node is NOT included in the result.
///
/// The no-exclusions shorthand for [`downstream_subgraph_excluding`]. Production
/// callers (the retry path) always pass the bounded-region back-edges to exclude,
/// so this bare form is now exercised only by this module's unit tests — kept as
/// the documented base case.
#[allow(dead_code)]
pub fn downstream_subgraph(pipeline: &PipelineDef, node_id: &str) -> HashSet<String> {
    downstream_subgraph_excluding(pipeline, node_id, &HashSet::new())
}

/// Like [`downstream_subgraph`], but skips the edges whose global index (into
/// `pipeline.edges`) is in `excluded_edges`. The starting node is NOT included.
///
/// The retry path uses this to walk a loop's *forward* slice only: excluding a
/// bounded region's re-entry (back) edges (see
/// [`crate::domain::loop_region::bounded_reentry_edges`]) stops the walk from stepping
/// backward through the entry into an earlier member of the *same lap* — work
/// that a retry must leave untouched. In an acyclic graph "reachable-from" is
/// "downstream"; inside a cycle it is not, and this is the correction.
pub fn downstream_subgraph_excluding(
    pipeline: &PipelineDef,
    node_id: &str,
    excluded_edges: &HashSet<usize>,
) -> HashSet<String> {
    let mut visited = HashSet::new();
    visited.insert(node_id.to_string());
    let mut queue = vec![node_id.to_string()];

    while let Some(current) = queue.pop() {
        for (idx, edge) in pipeline.edges.iter().enumerate() {
            if excluded_edges.contains(&idx) {
                continue;
            }
            if edge.source.node == current {
                let target = &edge.target.node;
                if visited.insert(target.clone()) {
                    queue.push(target.clone());
                }
            }
        }
    }

    visited.remove(node_id);
    visited
}

/// Returns the number of pipeline nodes that are not yet completed.
/// Excludes Start and End control-flow nodes from the count.
// #494: exercised only by this module's unit tests since demotion; kept as a tested helper.
#[allow(dead_code)]
pub fn nodes_remaining(pipeline: &PipelineDef, run_state: &RunState) -> usize {
    pipeline
        .nodes
        .iter()
        .filter(|n| !matches!(n.node_type, NodeType::Start | NodeType::End))
        .filter(|n| {
            !run_state
                .nodes
                .get(&n.id)
                .is_some_and(|ns| ns.status.is_settled_complete())
        })
        .count()
}

/// What the plays of `tests/use_cases/plays.rs` do not go through.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{graph_text, journal, loop_region};
    use pretty_assertions::assert_eq;

    fn graph(text: &str) -> PipelineDef {
        let file = graph_text::pipeline(text).to_string();
        pdo_pipeline::domain::pipeline::parse_pipeline(&file)
            .unwrap()
            .pipeline
    }

    fn named(nodes: impl IntoIterator<Item = String>) -> String {
        let mut nodes: Vec<_> = nodes.into_iter().collect();
        nodes.sort();
        nodes.join(" ")
    }

    /// A retry resets what comes after the node on its lap, not the members before it.
    #[test]
    fn what_comes_after_a_node() {
        let pipeline = graph(
            r#"
start -> plan
plan -> build
plan -> aside
build -> check
check -> build when {"verdict": {"eq": "FAIL"}}
check -> ship else
ship -> end
loop {"id": "fix", "kind": "bounded", "members": ["build", "check"], "max_iter": 3}
"#,
        );
        let back = loop_region::bounded_reentry_edges(&pipeline);
        let after = |node| named(downstream_subgraph_excluding(&pipeline, node, &back));
        assert_eq!(after("start"), "aside build check end plan ship");
        assert_eq!(after("plan"), "aside build check end ship");
        assert_eq!(after("build"), "check end ship");
        assert_eq!(after("check"), "end ship");
        assert_eq!(after("aside"), "");
        let anywhere = downstream_subgraph_excluding(&pipeline, "check", &HashSet::new());
        assert_eq!(named(anywhere), "build end ship");
    }

    #[test]
    fn the_nodes_ready_at_launch() {
        let pipeline = graph(
            r#"
start -> first
start -> item
start -> choice
start -> maybe when {"iter": {"eq": 1}}
aside -> after
root -> end
loop {"id": "fan", "kind": "collection", "members": ["item"], "over": "items"}
node {"id": "aside", "on_demand": true}
node {"id": "choice", "type": "switch", "inputs": [{"name": "in"}], "outputs": [{"name": "default"}]}
choice.default -> end
"#,
        );
        let ready = |events: &str| {
            named(ready_nodes(
                &pipeline,
                &journal::run(&format!("> run_started\n{events}")),
            ))
        };
        // `item` has no producer to fan it out; the others wait for a gesture or a verdict.
        assert_eq!(ready(""), "first item root");
        assert_eq!(
            ready("> node_started first#1\n> node_waiting item#1"),
            "root"
        );
        assert_eq!(
            ready("> node_started aside#1\n> node_completed aside#1"),
            "after first item root"
        );
    }

    /// Once the Run is on its way: a guarded edge waits for its loop to be over, and a branch not taken
    /// starts nothing by itself.
    #[test]
    fn the_nodes_ready_along_the_way() {
        let pipeline = graph(
            r#"
start -> notes
start -> coder
coder -> reviewer
reviewer -> coder when {"verdict": {"eq": "FAIL"}}
reviewer -> sum when {"verdict": {"eq": "PASS"}}
notes -> sum
notes -> aside when {"more": {"eq": true}}
aside -> after
sum -> end
after -> end
loop {"id": "review", "kind": "bounded", "members": ["coder", "reviewer"], "max_iter": 3}
"#,
        );
        let lap_1 = "> run_started\n> node_started notes#1\n> node_completed notes#1\n\
                     > node_started coder#1\n> node_completed coder#1\n> node_started reviewer#1\n";
        let answered = format!("{lap_1}> node_completed reviewer#1\n");
        let lap_2 = format!(
            "{answered}> loop_iter_started {{\"loop_node_id\": \"review\", \"iter\": 2}}\n"
        );
        let skipped = |by| {
            format!("{lap_1}> node_completed aside#1 {{\"skipped\": true, \"source\": \"{by}\"}}")
        };
        for (journal, ready) in [
            (lap_1.to_string(), ""),
            (answered.clone(), "sum"),
            (lap_2.clone(), ""),
            (format!("{lap_2}> node_started coder#2"), ""),
            (skipped("auto_skip_unreachable"), ""),
            (skipped("skip_node"), "after"),
        ] {
            let state = journal::run(&journal);
            assert_eq!(named(ready_nodes(&pipeline, &state)), ready, "{journal}");
        }
    }

    /// The nodes an old `loop` node repeats: a loop inside it counts for one.
    #[test]
    fn the_body_of_an_old_loop_node() {
        let pipeline = graph(
            r#"
lap.body -> work
work -> inner
work -> check
check -> work
inner.body -> deep
deep -> inner.break
check -> lap.break
lap.done -> end
empty.done -> end
open.body -> lost
lost -> end
open.done -> end
again.body -> redo
redo -> again.done
node {"id": "again", "type": "loop", "max_iter": 2, "inputs": [{"name": "in"}, {"name": "break"}], "outputs": [{"name": "body"}, {"name": "done"}]}
node {"id": "start", "type": "start"}
node {"id": "lap", "type": "loop", "max_iter": 2, "inputs": [{"name": "in"}, {"name": "break"}], "outputs": [{"name": "body"}, {"name": "done"}]}
node {"id": "inner", "type": "loop", "max_iter": 2, "inputs": [{"name": "in"}, {"name": "break"}], "outputs": [{"name": "body"}, {"name": "done"}]}
node {"id": "empty", "type": "loop", "max_iter": 2, "inputs": [{"name": "in"}, {"name": "break"}], "outputs": [{"name": "body"}, {"name": "done"}]}
node {"id": "open", "type": "loop", "max_iter": 2, "inputs": [{"name": "in"}, {"name": "break"}], "outputs": [{"name": "body"}, {"name": "done"}]}
"#,
        );
        let body = |node| match compute_body_subgraph(&pipeline, node) {
            Ok(nodes) => named(nodes),
            Err(error) => error.to_string(),
        };
        assert_eq!(body("lap"), "check inner work");
        assert_eq!(body("inner"), "deep");
        assert_eq!(body("again"), "redo");
        assert_eq!(body("work"), "loop node 'work' not found in pipeline");
        assert_eq!(
            body("empty"),
            "loop 'empty' has an empty body (body port wired to nothing)"
        );
        assert_eq!(
            body("open"),
            "loop 'open' body has no exit path back to break or done"
        );
    }

    /// The first member fed from outside, in the order of the members.
    #[test]
    fn the_entry_of_a_region() {
        let pipeline =
            graph("start -> a\na -> b\nb -> c\nc -> b\na -> c\nx -> y\ny -> x\nc -> end");
        let entry = |members: &[&str]| {
            region_entry(
                &pipeline,
                &members.iter().map(|m| m.to_string()).collect::<Vec<_>>(),
            )
        };
        assert_eq!(entry(&["b", "c"]).as_deref(), Some("b"));
        assert_eq!(entry(&["c", "b"]).as_deref(), Some("c"));
        assert_eq!(entry(&["x", "y"]), None);
    }
}
