//! Which upstream nodes delivered nothing to a consumer, and why (ADR-0082 §2:
//! a convergence consumes only the branches that fired).
//!
//! A source **delivers** to its consumer only when one of its edges into it
//! fired at the iteration the consumer reads ([`Routing::source_iters`]: the
//! latest completed one at spawn, [`input_resolution::source_iter`]; the one
//! completed by the read for an iteration that already ended),
//! judged by [`edge_router::fired_edges`], the predicate the scheduler routes
//! and prunes with (`scheduler::edges`, `scheduler::liveness`). A source that
//! completed but whose edge into the consumer did not fire is
//! [`Absence::NotTaken`], exactly like a pruned one.
//!
//! Pure: the producers' frontmatter is read by the application layer
//! (`application::scheduler::frontmatter::incoming_frontmatter`) and handed in
//! through [`Routing`].
//!
//! [`input_resolution::source_iter`]: crate::domain::input_resolution::source_iter

use std::collections::{HashMap, HashSet};

use crate::domain::edge_router;
use crate::domain::input_resolution::pools_every_lap;
use crate::domain::loop_region;
use crate::domain::scheduler;
use crate::domain::state::RunState;
use pdo_pipeline::domain::pipeline::{EdgeDef, NodeType, PipelineDef};

/// One producer's output frontmatter, as its outgoing `when:` clauses read it.
pub type Fields = HashMap<String, serde_yaml::Value>;

/// Why an upstream node has nothing for its consumer to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Absence {
    /// It has no completed iteration yet: the consumer was launched ahead of it
    /// (an on-demand node, ADR-0086, a force-started node).
    NotYet,
    /// Its branch was not taken: it was pruned, or it ran but none of its edges
    /// into the consumer fired at the iteration the consumer reads. A
    /// convergence consumes only the branches that fired (ADR-0082).
    NotTaken,
    /// It runs once per item of a `collection` whose list was empty: it never
    /// runs, and nothing will come (CORE-749).
    EmptyList,
}

/// What deciding « did this edge fire » needs beyond the graph and the state:
/// the iteration of each source the consumer reads, that source's frontmatter
/// at that iteration, and the Run's resolved variables.
pub struct Routing<'a> {
    /// Source node id -> the iteration the consumer reads
    /// ([`input_resolution::resolved_source_iters`] at spawn,
    /// [`input_resolution::resolved_iters_as_of`] for an ended iteration). A
    /// source missing from it is read at its latest completed iteration.
    ///
    /// [`input_resolution::resolved_source_iters`]: crate::domain::input_resolution::resolved_source_iters
    /// [`input_resolution::resolved_iters_as_of`]: crate::domain::input_resolution::resolved_iters_as_of
    pub source_iters: &'a HashMap<String, i64>,
    pub frontmatter_by_node: &'a HashMap<String, Fields>,
    pub vars: &'a HashMap<String, serde_yaml::Value>,
}

/// The upstream nodes feeding `node_id` (at `consumer_iter`) that delivered
/// nothing to read, and why. `Start` is never absent (it is the Run's prompt).
///
/// Keyed by source: a source is absent when **none** of its edges into
/// `node_id` delivered.
pub fn absent_sources(
    pipeline: &PipelineDef,
    run_state: &RunState,
    node_id: &str,
    consumer_iter: i64,
    routing: &Routing<'_>,
) -> HashMap<String, Absence> {
    let mut seen = HashSet::new();
    pipeline
        .edges
        .iter()
        .filter(|e| e.target.node == node_id)
        .map(|e| e.source.node.as_str())
        .filter(|src| seen.insert(*src))
        .filter(|src| node_type(pipeline, src) != Some(NodeType::Start))
        .filter_map(|src| {
            absence_of(pipeline, run_state, src, node_id, consumer_iter, routing)
                .map(|absence| (src.to_string(), absence))
        })
        .collect()
}

fn node_type(pipeline: &PipelineDef, id: &str) -> Option<NodeType> {
    pipeline
        .nodes
        .iter()
        .find(|n| n.id == id)
        .map(|n| n.node_type.clone())
}

/// Why `src` delivered nothing to `consumer`, or `None` when it delivered.
fn absence_of(
    pipeline: &PipelineDef,
    run_state: &RunState,
    src: &str,
    consumer: &str,
    consumer_iter: i64,
    routing: &Routing<'_>,
) -> Option<Absence> {
    let latest = run_state.latest_completed_iter(src);
    if latest.is_none() && ran_for_no_item(pipeline, run_state, src) {
        return Some(Absence::EmptyList);
    }
    if run_state.delivers_nothing(src) {
        return Some(Absence::NotTaken);
    }
    let Some(latest) = latest else {
        return Some(Absence::NotYet);
    };
    let src_iter = routing.source_iters.get(src).copied().unwrap_or(latest);
    // Conservative, as `liveness`: a Switch (or a structural Loop) routes by
    // port, not by `when:`; a pooled edge (`repeated`, a collection's exit) is
    // not judged per lap here.
    if matches!(
        node_type(pipeline, src),
        Some(NodeType::Switch | NodeType::Loop)
    ) {
        return None;
    }
    let into_consumer: Vec<&EdgeDef> = pipeline
        .edges
        .iter()
        .filter(|e| e.source.node == src && e.target.node == consumer)
        .collect();
    if into_consumer.iter().any(|e| pools_every_lap(pipeline, e)) {
        return None;
    }
    let not_taken = |delivered: bool| (!delivered).then_some(Absence::NotTaken);
    // A force route replaced the producer's `when:` edges: it fired towards its
    // target only.
    if let Some(target) = run_state.forced_routes.get(src) {
        return not_taken(target == consumer);
    }
    if let Some(region) = loop_region::bounded_region_for_member(pipeline, src) {
        let consumer_in_region = region.members.iter().any(|m| m == consumer);
        // A force-routed region exits towards its target only.
        if !consumer_in_region {
            if let Some(target) = run_state.forced_routes.get(region.id.as_str()) {
                return not_taken(target == consumer);
            }
        }
        // A loop lap reads only what ran at this lap: a member whose latest
        // completed lap is behind the consumer's did not run at this one. A
        // back-edge (re-entry) is read from the previous lap by design.
        if consumer_in_region
            && src_iter < consumer_iter
            && loop_region::bounded_region_reentered_by_edge(pipeline, src, consumer).is_none()
        {
            return Some(Absence::NotTaken);
        }
    }
    let empty = Fields::new();
    let fm = routing.frontmatter_by_node.get(src).unwrap_or(&empty);
    let outgoing: Vec<&EdgeDef> = pipeline
        .edges
        .iter()
        .filter(|e| e.source.node == src)
        .collect();
    // The cap of its loop, which a guard may read, can have changed since a
    // consumer that already ran was launched: its edge fired under the declared one
    // or the one in force.
    let nodes = &run_state.nodes;
    let already_ran = nodes.get(consumer).is_some_and(|n| {
        n.iterations.iter().any(|i| i.iter == consumer_iter)
            && !n.waits_for_its_first_start(consumer_iter)
    });
    let in_force = scheduler::vars_read_by(pipeline, run_state, src, routing.vars);
    let fired = |vars| {
        let edges = edge_router::fired_edges(&outgoing, fm, vars, src_iter);
        edges.iter().any(|e| e.target.node == consumer)
    };
    let past_the_limit = || {
        let mut limits = into_consumer.iter().filter(|e| e.limit);
        limits.any(|e| {
            let vars = routing.vars;
            scheduler::delivers_past_the_limit(
                pipeline,
                run_state,
                e,
                src_iter,
                fm,
                vars,
                already_ran,
            )
        })
    };
    not_taken(fired(&in_force) || (already_ran && fired(routing.vars)) || past_the_limit())
}

/// Is `src` a member of a collection that found its list empty?
fn ran_for_no_item(pipeline: &PipelineDef, run_state: &RunState, src: &str) -> bool {
    loop_region::collection_region_for_member(pipeline, src)
        .and_then(|region| run_state.collection_states.get(region.id.as_str()))
        .is_some_and(|fan_out| fan_out.done && fan_out.total_items == 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::state::{IterationInfo, NodeState, NodeStatus};
    use pretty_assertions::assert_eq;

    /// `gen` (when `verdict = pass`) and `slow` converge on `both`; `gen`'s
    /// `else` goes to `other`.
    const CONVERGE: &str = r#"
name: converge
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: gen, name: gen, type: agent, outputs: [{ name: draft }] }
  - { id: slow, name: slow, type: agent, outputs: [{ name: note }] }
  - { id: other, name: other, type: agent, outputs: [{ name: out }] }
  - { id: both, name: both, type: agent, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: gen, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: slow, port: task } }
  - source: { node: gen, port: draft }
    target: { node: both, port: draft }
    when: { verdict: { eq: pass } }
  - { source: { node: gen, port: draft }, target: { node: other, port: in }, else: true }
  - { source: { node: slow, port: note }, target: { node: both, port: note } }
  - { source: { node: both, port: out }, target: { node: end, port: result } }
"#;

    /// Bounded region {a, b, c}: `a -> b` when `route = b`, `a -> c` else,
    /// `b -> c`, back-edge `c -> a`; `prep` feeds the entry from outside; `c`
    /// exits to `out` on PASS.
    const LOOP: &str = r#"
name: lap
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: prep, name: prep, type: agent, outputs: [{ name: out }] }
  - { id: a, name: a, type: agent, outputs: [{ name: out }] }
  - { id: b, name: b, type: agent, outputs: [{ name: out }] }
  - { id: c, name: c, type: agent, outputs: [{ name: out }] }
  - { id: out, name: out, type: agent, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: prep, port: task } }
  - { source: { node: prep, port: out }, target: { node: a, port: task } }
  - source: { node: a, port: out }
    target: { node: b, port: in }
    when: { route: { eq: b } }
  - { source: { node: a, port: out }, target: { node: c, port: from_a }, else: true }
  - { source: { node: b, port: out }, target: { node: c, port: from_b } }
  - source: { node: c, port: out }
    target: { node: a, port: again }
    when: { verdict: { eq: FAIL } }
  - source: { node: c, port: out }
    target: { node: out, port: in }
    when: { verdict: { eq: PASS } }
  - { source: { node: out, port: out }, target: { node: end, port: result } }
loops:
  - { id: lap_loop, kind: bounded, members: [a, b, c], max_iter: 3 }
"#;

    fn parse(yaml: &str) -> PipelineDef {
        pdo_pipeline::domain::pipeline::parse_pipeline(yaml)
            .expect("fixture parses")
            .pipeline
    }

    fn node(id: &str, laps: &[(i64, NodeStatus)]) -> NodeState {
        let (iter, status) = laps.last().cloned().expect("at least one lap");
        NodeState {
            missing_skills: Vec::new(),
            skipped_skills: Vec::new(),
            declared_env: Vec::new(),
            agent: None,
            skills: None,
            isolated_worktree: None,
            harness: None,
            cost: None,
            node_id: id.into(),
            status,
            iter,
            started_at: Some("t0".into()),
            completed_at: None,
            failure_reason: None,
            skip_reason: None,
            pruned: false,
            iterations: laps
                .iter()
                .map(|(iter, status)| IterationInfo {
                    iter: *iter,
                    status: status.clone(),
                    started_at: Some("t0".into()),
                    completed_at: None,
                    interactive: false,
                    completion_released: false,
                    waited_ms: 0,
                    open_wait_since: None,
                })
                .collect(),
            frontmatter_retries: 0,
            frontmatter_violations: Vec::new(),
            missing_outputs: Vec::new(),
            delivery: None,
            awaiting: None,
            set_aside: false,
        }
    }

    const DONE: NodeStatus = NodeStatus::Completed;

    fn state(nodes: &[(&str, &[(i64, NodeStatus)])]) -> RunState {
        let mut s = RunState::new("run-1".into(), "p".into());
        for (id, laps) in nodes {
            s.nodes.insert((*id).into(), node(id, laps));
        }
        s
    }

    fn fm(entries: &[(&str, &str, &str)]) -> HashMap<String, Fields> {
        let mut by_node: HashMap<String, Fields> = HashMap::new();
        for (id, key, value) in entries {
            by_node
                .entry((*id).into())
                .or_default()
                .insert((*key).into(), serde_yaml::Value::String((*value).into()));
        }
        by_node
    }

    fn absent(
        pipeline: &PipelineDef,
        s: &RunState,
        consumer: &str,
        iter: i64,
        frontmatter: &HashMap<String, Fields>,
    ) -> HashMap<String, Absence> {
        let vars = HashMap::new();
        let source_iters =
            crate::domain::input_resolution::resolved_source_iters(pipeline, s, consumer, iter);
        let routing = Routing {
            source_iters: &source_iters,
            frontmatter_by_node: frontmatter,
            vars: &vars,
        };
        absent_sources(pipeline, s, consumer, iter, &routing)
    }

    fn not_taken(src: &str) -> HashMap<String, Absence> {
        HashMap::from([(src.to_string(), Absence::NotTaken)])
    }

    fn converged() -> RunState {
        state(&[("gen", &[(1, DONE)]), ("slow", &[(1, DONE)])])
    }

    /// `c` leaves for `out` at the last lap, `$laps`: 2, raised to 4 since. At lap
    /// 3 the edge does not fire. `out` that ran was fed under the former cap.
    #[test]
    fn a_guard_on_the_cap_is_read_under_the_one_in_force() {
        let yaml = LOOP
            .replace("max_iter: 3", "max_iter: $laps")
            .replace("{ verdict: { eq: PASS } }", "{ iter: { gte: $laps } }");
        let pipeline = parse(&yaml);
        let laps = [(1, DONE), (2, DONE), (3, DONE)];
        let vars = HashMap::from([("laps".to_string(), serde_yaml::Value::from(2))]);
        let absent = |s: &RunState| {
            let routing = Routing {
                source_iters: &HashMap::from([("c".to_string(), 3)]),
                frontmatter_by_node: &HashMap::new(),
                vars: &vars,
            };
            absent_sources(&pipeline, s, "out", 1, &routing)
        };
        let mut s = state(&[("a", &laps), ("c", &laps)]);
        s.region_max_iter_overrides.insert("lap_loop".into(), 4);

        assert_eq!(absent(&s), not_taken("c"));
        s.nodes.insert("out".into(), node("out", &[(1, DONE)]));
        assert_eq!(absent(&s), HashMap::new());
    }

    #[test]
    fn a_completed_source_whose_edge_did_not_fire_is_not_taken() {
        let fm = fm(&[("gen", "verdict", "other")]);
        assert_eq!(
            absent(&parse(CONVERGE), &converged(), "both", 1, &fm),
            not_taken("gen")
        );
    }

    #[test]
    fn a_source_whose_edge_fired_is_delivered() {
        let fm = fm(&[("gen", "verdict", "pass")]);
        assert_eq!(
            absent(&parse(CONVERGE), &converged(), "both", 1, &fm),
            HashMap::new()
        );
    }

    #[test]
    fn the_else_edge_follows_the_same_rule() {
        let pipeline = parse(CONVERGE);
        let s = converged();
        let pass = fm(&[("gen", "verdict", "pass")]);
        let other = fm(&[("gen", "verdict", "other")]);
        assert_eq!(absent(&pipeline, &s, "other", 1, &pass), not_taken("gen"));
        assert_eq!(absent(&pipeline, &s, "other", 1, &other), HashMap::new());
    }

    #[test]
    fn a_loop_lap_reads_only_the_members_that_ran_at_this_lap() {
        let pipeline = parse(LOOP);
        // Lap 1: a routed to b, so c reads b; a's `else` into c did not fire.
        let lap1 = state(&[
            ("prep", &[(1, DONE)]),
            ("a", &[(1, DONE)]),
            ("b", &[(1, DONE)]),
        ]);
        let fm1 = fm(&[("a", "route", "b")]);
        assert_eq!(absent(&pipeline, &lap1, "c", 1, &fm1), not_taken("a"));

        // Lap 2: a routed to c directly; b ran at lap 1 only.
        let lap2 = state(&[
            ("prep", &[(1, DONE)]),
            ("a", &[(1, DONE), (2, DONE)]),
            ("b", &[(1, DONE)]),
            ("c", &[(1, DONE)]),
        ]);
        let fm2 = fm(&[("a", "route", "c"), ("c", "verdict", "FAIL")]);
        assert_eq!(absent(&pipeline, &lap2, "c", 2, &fm2), not_taken("b"));
    }

    #[test]
    fn a_back_edge_and_an_external_feeder_keep_feeding_the_entry() {
        // #195/#199: the feeder ran at iter 1 only; the back-edge comes from the
        // previous lap by design.
        let pipeline = parse(LOOP);
        let s = state(&[
            ("prep", &[(1, DONE)]),
            ("a", &[(1, DONE)]),
            ("b", &[(1, DONE)]),
            ("c", &[(1, DONE)]),
        ]);
        let fm = fm(&[("a", "route", "b"), ("c", "verdict", "FAIL")]);
        assert_eq!(absent(&pipeline, &s, "a", 2, &fm), HashMap::new());
    }

    #[test]
    fn switch_producers_pooled_edges_and_start_stay_delivered() {
        let fm = fm(&[("gen", "verdict", "other")]);
        let s = converged();

        let mut switch = parse(CONVERGE);
        switch
            .nodes
            .iter_mut()
            .find(|n| n.id == "gen")
            .unwrap()
            .node_type = NodeType::Switch;
        assert_eq!(absent(&switch, &s, "both", 1, &fm), HashMap::new());

        let mut repeated = parse(CONVERGE);
        repeated
            .edges
            .iter_mut()
            .find(|e| e.source.node == "gen" && e.target.node == "both")
            .unwrap()
            .repeated = true;
        assert_eq!(absent(&repeated, &s, "both", 1, &fm), HashMap::new());

        assert_eq!(absent(&parse(CONVERGE), &s, "gen", 1, &fm), HashMap::new());
    }

    #[test]
    fn a_forced_route_fires_towards_its_target_only() {
        let pipeline = parse(CONVERGE);
        let other = fm(&[("gen", "verdict", "other")]);
        let pass = fm(&[("gen", "verdict", "pass")]);
        let mut s = converged();
        s.forced_routes.insert("gen".into(), "both".into());
        assert_eq!(absent(&pipeline, &s, "both", 1, &other), HashMap::new());

        s.forced_routes.insert("gen".into(), "other".into());
        assert_eq!(absent(&pipeline, &s, "both", 1, &pass), not_taken("gen"));
    }

    #[test]
    fn a_force_routed_region_exits_towards_its_target_only() {
        let pipeline = parse(LOOP);
        let fm = fm(&[("c", "verdict", "FAIL")]);
        let mut s = state(&[("c", &[(1, DONE), (2, DONE), (3, DONE)])]);
        s.forced_routes.insert("lap_loop".into(), "out".into());
        assert_eq!(absent(&pipeline, &s, "out", 1, &fm), HashMap::new());

        s.forced_routes.insert("lap_loop".into(), "end".into());
        assert_eq!(absent(&pipeline, &s, "out", 1, &fm), not_taken("c"));
    }

    #[test]
    fn a_pruned_source_is_not_taken_and_a_source_not_run_yet_is_not_yet() {
        let pipeline = parse(CONVERGE);
        let fm = fm(&[]);
        let mut s = state(&[("gen", &[(1, NodeStatus::Skipped)])]);
        s.nodes.get_mut("gen").unwrap().pruned = true;
        assert_eq!(
            absent(&pipeline, &s, "both", 1, &fm),
            HashMap::from([
                ("gen".to_string(), Absence::NotTaken),
                ("slow".to_string(), Absence::NotYet),
            ])
        );
    }

    /// `slow` runs once per item of a collection: over an empty list it never runs,
    /// and until that list is known it is not done yet. A lap played by hand counts.
    #[test]
    fn a_source_of_an_empty_collection_has_an_empty_list_once_it_is_known() {
        let mut pipeline = parse(CONVERGE);
        pipeline.loops = parse(&LOOP.replace(
            "bounded, members: [a, b, c], max_iter: 3",
            "collection, over: xs, members: [slow]",
        ))
        .loops;
        let fm = fm(&[("gen", "verdict", "pass")]);
        let mut s = state(&[("gen", &[(1, DONE)])]);
        let found = |total_items, done| crate::domain::state::CollectionState {
            region_id: "lap_loop".into(),
            total_items,
            done,
            entry: String::new(),
            members: Vec::new(),
        };
        let slow = |absence| HashMap::from([("slow".to_string(), absence)]);

        assert_eq!(absent(&pipeline, &s, "both", 1, &fm), slow(Absence::NotYet));
        s.collection_states
            .insert("lap_loop".into(), found(2, false));
        assert_eq!(absent(&pipeline, &s, "both", 1, &fm), slow(Absence::NotYet));
        s.collection_states
            .insert("lap_loop".into(), found(0, true));
        assert_eq!(
            absent(&pipeline, &s, "both", 1, &fm),
            slow(Absence::EmptyList)
        );
        s.nodes.insert("slow".into(), node("slow", &[(1, DONE)]));
        assert_eq!(absent(&pipeline, &s, "both", 1, &fm), HashMap::new());
    }

    #[test]
    fn an_operator_skip_delivers_its_unconditional_edges_only() {
        // Skipped, not pruned: routed like the scheduler does, on an empty
        // frontmatter.
        let pipeline = parse(CONVERGE);
        let s = state(&[
            ("gen", &[(1, NodeStatus::Skipped)]),
            ("slow", &[(1, NodeStatus::Skipped)]),
        ]);
        assert_eq!(absent(&pipeline, &s, "both", 1, &fm(&[])), not_taken("gen"));
    }
}
