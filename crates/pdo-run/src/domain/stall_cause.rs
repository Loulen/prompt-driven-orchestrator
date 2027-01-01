//! What a Run at rest waits for, when no node of it failed: the causes its
//! user reads after `run_stalled:` ([`crate::domain::run_stall`]).

use std::collections::{HashMap, HashSet};

use crate::domain::edge_router;
use crate::domain::graph_resolver::reaches;
use crate::domain::loop_region::{bounded_region_for_member, bounded_region_reentered_by_edge};
use crate::domain::on_demand::is_unlaunched;
use crate::domain::run_stall::{blocked_behind, is_failed, nothing_can_start};
use crate::domain::scheduler::{
    awaited_by_a_route, effective_region_max_iter, is_followed_past_the_limit, unreachable_nodes,
};
use crate::domain::state::{LoopState, NodeState, NodeStatus, RunState};
use pdo_pipeline::domain::pipeline::{
    limit_edge_of, EdgeDef, LoopKind, NodeDef, NodeType, PipelineDef,
};

/// The causes said at most: the first ones explain the others.
const MAX_CAUSES: usize = 3;

type Fields = HashMap<String, serde_yaml::Value>;

/// Why a Run whose routing is over waits for its user: the nodes that failed, and
/// those stopped on the way to `End`, which only a person starts again, else
/// [`stall_cause`].
pub fn rest_reason(
    pipeline: &PipelineDef,
    run_state: &RunState,
    frontmatter_by_node: &HashMap<String, Fields>,
    vars: &Fields,
) -> String {
    let run = Stalled {
        pipeline,
        run_state,
        frontmatter_by_node,
        vars,
    };
    let blockers = run.blockers();
    if blockers.is_empty() {
        let cause = stall_cause(pipeline, run_state, frontmatter_by_node, vars);
        return nothing_can_start(&cause);
    }
    blocked_behind(&blockers.join(", "))
}

/// Why nothing starts in this Run, the likeliest first: its open loops and
/// collections, the on-demand nodes it reached, the nodes held by an edge back
/// without condition, the other nodes `End` waits for. A node behind one of them
/// is left out: it says nothing more.
pub fn stall_cause(
    pipeline: &PipelineDef,
    run_state: &RunState,
    frontmatter_by_node: &HashMap<String, Fields>,
    vars: &Fields,
) -> String {
    let run = Stalled {
        pipeline,
        run_state,
        frontmatter_by_node,
        vars,
    };
    let mut causes = run.open_loops();
    causes.extend(run.open_collections());
    causes.extend(run.nodes_never_started());
    causes.truncate(MAX_CAUSES);
    if causes.is_empty() {
        return "no completed node leads to End".to_string();
    }
    causes.join("; ")
}

struct Stalled<'a> {
    pipeline: &'a PipelineDef,
    run_state: &'a RunState,
    frontmatter_by_node: &'a HashMap<String, Fields>,
    vars: &'a Fields,
}

impl Stalled<'_> {
    /// The nodes that hold the Run, by name: every failed one, as none lets it end,
    /// and the stopped ones. Not a stopped one beside the path to `End`, nor one
    /// whose followers started without it.
    fn blockers(&self) -> Vec<&str> {
        let awaited: Vec<String> = self
            .run_state
            .forced_routes
            .keys()
            .flat_map(|source| {
                let (pipeline, run_state) = (self.pipeline, self.run_state);
                let by_node = self.frontmatter_by_node;
                awaited_by_a_route(pipeline, run_state, source, by_node, self.vars)
            })
            .collect();
        // `End` reached by `Start` waits for every node of the Run.
        let every_node = self
            .pipeline
            .edges
            .iter()
            .any(|e| self.is_start(&e.source.node) && self.is_end(&e.target.node));
        let nodes = self.run_state.nodes.values();
        let in_the_way =
            |id: &str| every_node || awaited.iter().any(|a| a == id) || self.holds_end(id);
        let mut blockers: Vec<&str> = nodes
            .filter(|n| is_failed(n) || (n.status == NodeStatus::Stopped && in_the_way(&n.node_id)))
            .map(|n| n.node_id.as_str())
            .collect();
        blockers.sort_unstable();
        blockers
    }

    /// Does `End` wait for `stopped`: does it lead there through nodes that have
    /// yet to start, or to run again in the open loop they share?
    fn holds_end(&self, stopped: &str) -> bool {
        let open = self.open_members();
        let is_to_come = |source: &str, target: &str| {
            let shares_its_loop = || {
                bounded_region_for_member(self.pipeline, source)
                    .is_some_and(|r| r.members.iter().any(|m| m == target))
            };
            !self.run_state.nodes.contains_key(target)
                || (open.contains(&target) && shares_its_loop())
        };
        let mut seen = HashSet::from([stopped]);
        let mut queue = vec![stopped];
        while let Some(source) = queue.pop() {
            for edge in self
                .pipeline
                .edges
                .iter()
                .filter(|e| e.source.node == source)
            {
                let target = edge.target.node.as_str();
                if self.is_end(target) {
                    return true;
                }
                if is_to_come(source, target) && seen.insert(target) {
                    queue.push(target);
                }
            }
        }
        false
    }

    fn open_loops(&self) -> Vec<String> {
        let mut open: Vec<&LoopState> = self
            .run_state
            .loop_states
            .values()
            .filter(|l| !l.done && !self.was_left(l))
            .collect();
        open.sort_by(|a, b| a.loop_node_id.cmp(&b.loop_node_id));
        open.iter()
            .map(|l| {
                let region = self.pipeline.loops.iter().find(|r| r.id == l.loop_node_id);
                let max = region.map_or(l.max_iter, |r| {
                    effective_region_max_iter(self.run_state, r, self.vars)
                });
                format!(
                    "loop `{}` stopped at lap {} of {max}: nothing starts its next lap or leaves it",
                    l.loop_node_id, l.current_iter
                )
            })
            .collect()
    }

    /// Did the routing leave this loop? Its state stays open then (see
    /// [`LoopState::done`]): a route was forced out of it, it ran out of laps and has
    /// a « limit reached » edge, or its current lap fired an edge out and none back.
    fn was_left(&self, state: &LoopState) -> bool {
        let Some(region) = self
            .pipeline
            .loops
            .iter()
            .find(|r| r.id == state.loop_node_id && r.kind == LoopKind::Bounded)
        else {
            return false;
        };
        let forced = &self.run_state.forced_routes;
        let is_member = |id: &str| region.members.iter().any(|m| m == id);
        if forced.contains_key(&region.id)
            || forced.iter().any(|(s, t)| is_member(s) && !is_member(t))
        {
            return true;
        }
        if limit_edge_of(self.pipeline, region).is_some_and(|e| self.fired(e)) {
            return true;
        }
        let of_the_lap = |id: &str| {
            let node = self.run_state.nodes.get(id);
            is_member(id) && node.is_some_and(|n| n.iter == state.current_iter)
        };
        let fired: Vec<&EdgeDef> = self
            .pipeline
            .edges
            .iter()
            .filter(|e| of_the_lap(&e.source.node) && self.fired(e))
            .collect();
        let goes_back = |e: &&EdgeDef| {
            bounded_region_reentered_by_edge(self.pipeline, &e.source.node, &e.target.node)
                .is_some()
        };
        fired.iter().any(|e| !is_member(&e.target.node)) && !fired.iter().any(goes_back)
    }

    fn open_collections(&self) -> Vec<String> {
        let regions = self.run_state.collection_states.values();
        let legacy = self.run_state.foreach_states.values();
        let mut open: Vec<(&str, i64)> = regions
            .filter(|c| !c.done)
            .map(|c| (c.region_id.as_str(), c.total_items))
            .chain(
                legacy
                    .filter(|f| !f.done)
                    .map(|f| (f.foreach_node_id.as_str(), f.total_items)),
            )
            .collect();
        open.sort_unstable();
        open.iter()
            .map(|(id, items)| {
                format!(
                    "collection `{id}` is still open: nothing closes it after its {items} item(s)"
                )
            })
            .collect()
    }

    /// The first nodes of each path the Run did not take to `End`: the on-demand
    /// ones, those an edge back holds, then the others.
    fn nodes_never_started(&self) -> Vec<String> {
        // Behind an open loop or collection, it is the region that is waited for.
        let mut behind: Vec<&str> = self.open_members();
        let dead: Vec<String> = unreachable_nodes(
            self.pipeline,
            self.run_state,
            self.frontmatter_by_node,
            self.vars,
        )
        .into_iter()
        .map(|skip| skip.node_id)
        .collect();
        let missing: Vec<&NodeDef> = self
            .pipeline
            .nodes
            .iter()
            .filter(|n| {
                !matches!(
                    n.node_type,
                    NodeType::Start | NodeType::End | NodeType::Loop | NodeType::Switch
                )
            })
            .filter(|n| !self.run_state.nodes.contains_key(&n.id) && !dead.contains(&n.id))
            .filter(|n| self.leads_to_end(&n.id))
            .collect();

        let mut causes = Vec::new();
        for node in &missing {
            if is_unlaunched(self.pipeline, self.run_state, &node.id) && self.is_reached(&node.id) {
                causes.push(format!(
                    "`{}` starts on demand only: start it to go on",
                    node.id
                ));
                behind.push(&node.id);
            }
        }
        for node in missing.iter().filter(|n| !n.on_demand) {
            if let Some(back) = self.held_by_edge_back(&node.id) {
                causes.push(held_cause(&node.id, back));
                behind.push(&node.id);
            }
        }
        for node in missing.iter().filter(|n| !n.on_demand) {
            let id = node.id.as_str();
            let follows = |other: &str| reaches(self.pipeline, other, id);
            // Two nodes of a same cycle follow each other: the first one says it.
            let waits_for_another = missing
                .iter()
                .any(|m| m.id != id && follows(&m.id) && !reaches(self.pipeline, id, &m.id));
            if !behind.iter().any(|b| *b == id || follows(b)) && !waits_for_another {
                causes.push(format!("`{id}` never started, and End waits for it"));
                behind.push(id);
            }
        }
        causes
    }

    /// The members of the loops and collections the Run is still in.
    fn open_members(&self) -> Vec<&str> {
        let states = &self.run_state.loop_states;
        let collections = &self.run_state.collection_states;
        self.pipeline
            .loops
            .iter()
            .filter(|r| {
                states
                    .get(&r.id)
                    .is_some_and(|l| !l.done && !self.was_left(l))
                    || collections.get(&r.id).is_some_and(|c| !c.done)
            })
            .flat_map(|r| r.members.iter().map(String::as_str))
            .collect()
    }

    fn leads_to_end(&self, id: &str) -> bool {
        let mut ends = self
            .pipeline
            .nodes
            .iter()
            .filter(|n| n.node_type == NodeType::End)
            .peekable();
        ends.peek().is_none() || ends.any(|end| reaches(self.pipeline, id, &end.id))
    }

    /// Did the routing lead to `id`: is it a root, or did an edge into it fire?
    fn is_reached(&self, id: &str) -> bool {
        let mut into = self.edges_into(id).peekable();
        into.peek().is_none() || into.any(|e| self.is_start(&e.source.node) || self.fired(e))
    }

    /// The edge without condition that comes back to `id`, reached but never
    /// started, from a node that runs after it.
    fn held_by_edge_back<'b>(&'b self, id: &'b str) -> Option<&'b EdgeDef> {
        if !self.is_reached(id) {
            return None;
        }
        self.edges_into(id).find(|e| {
            let source = e.source.node.as_str();
            !e.is_guarded()
                && !self.run_state.nodes.contains_key(source)
                && (source == id || reaches(self.pipeline, id, source))
        })
    }

    /// Did this edge fire at the last lap of its source, a node that settled?
    fn fired(&self, edge: &EdgeDef) -> bool {
        if edge.limit {
            let (pipeline, run_state) = (self.pipeline, self.run_state);
            let by_node = self.frontmatter_by_node;
            return is_followed_past_the_limit(pipeline, run_state, edge, by_node, self.vars);
        }
        let source = edge.source.node.as_str();
        let settled = |n: &&NodeState| n.status.is_settled_complete() && !n.pruned;
        let Some(node) = self.run_state.nodes.get(source).filter(settled) else {
            return false;
        };
        // Its siblings decide too: an `else` fires when none of them does.
        let edges = self.pipeline.edges.iter();
        let outgoing: Vec<&EdgeDef> = edges.filter(|e| e.source.node == source).collect();
        let none = HashMap::new();
        let fields = self.frontmatter_by_node.get(source).unwrap_or(&none);
        edge_router::fired_edges(&outgoing, fields, self.vars, node.iter)
            .iter()
            .any(|fired| std::ptr::eq(*fired, edge))
    }

    fn edges_into<'b>(&'b self, id: &'b str) -> impl Iterator<Item = &'b EdgeDef> {
        let edges = self.pipeline.edges.iter();
        edges.filter(move |e| e.target.node == id)
    }

    fn is_end(&self, id: &str) -> bool {
        let mut nodes = self.pipeline.nodes.iter();
        nodes.any(|n| n.id == id && n.node_type == NodeType::End)
    }

    fn is_start(&self, id: &str) -> bool {
        let mut nodes = self.pipeline.nodes.iter();
        nodes.any(|n| n.id == id && n.node_type == NodeType::Start)
    }
}

fn held_cause(id: &str, back: &EdgeDef) -> String {
    let source = &back.source.node;
    let waits_for = if source == id {
        "itself".to_string()
    } else {
        format!("`{source}`, which runs after it")
    };
    format!(
        "`{id}` never started: it waits for {waits_for} \
         (the edge back `{source} -> {id}` has no condition)"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::event::{Event, EventKind};
    use crate::domain::projection::project;
    use pdo_pipeline::domain::pipeline::parse_pipeline;
    use pretty_assertions::assert_eq;
    use serde_json::json;

    /// A pipeline of `script` nodes between Start and End. An edge reads
    /// `a -> b`, or `a -> b VERDICT` for the one that verdict fires; a node
    /// `rev?` starts on demand; `loops` is the YAML list of the regions.
    fn pipeline(nodes: &str, edges: &[&str], loops: &str) -> PipelineDef {
        let mut yaml = String::from(
            "name: p\nversion: \"1.0\"\nnodes:\n\
             \x20 - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }\n\
             \x20 - { id: end, name: End, type: end, inputs: [{ name: result }] }\n",
        );
        for node in nodes.split_whitespace() {
            let id = node.trim_end_matches('?');
            let on_demand = node.ends_with('?');
            yaml += &format!(
                "  - {{ id: {id}, name: {id}, type: script, on_demand: {on_demand}, \
                 outputs: [{{ name: out }}] }}\n"
            );
        }
        yaml += "edges:\n";
        for edge in edges {
            let words: Vec<&str> = edge.split_whitespace().collect();
            let port = if words[0] == "start" {
                "user_prompt"
            } else {
                "out"
            };
            let when = words.get(3).map_or(String::new(), |verdict| {
                format!(", when: {{ verdict: {{ eq: {verdict} }} }}")
            });
            yaml += &format!(
                "  - {{ source: {{ node: {}, port: {port} }}, \
                 target: {{ node: {}, port: result }}{when} }}\n",
                words[0], words[2]
            );
        }
        yaml += &format!("loops: [{loops}]\n");
        parse_pipeline(&yaml).unwrap().pipeline
    }

    fn event(kind: EventKind, lap: Option<(&str, i64)>, payload: serde_json::Value) -> Event {
        Event {
            id: None,
            run_id: "r".into(),
            ts: "2026-12-24T00:00:00Z".into(),
            kind,
            node_id: lap.map(|(id, _)| id.into()),
            iter: lap.map(|(_, iter)| iter),
            payload: Some(payload),
        }
    }

    /// The cause of a Run whose nodes completed `laps`, in order, each with its
    /// verdict, once the events `regions` were written.
    fn cause(pipeline: &PipelineDef, regions: &[Event], laps: &[(&str, i64, &str)]) -> String {
        let mut log = vec![event(
            EventKind::RunStarted,
            None,
            json!({ "pipeline_name": "p" }),
        )];
        let mut verdicts: HashMap<String, Fields> = HashMap::new();
        for (id, iter, verdict) in laps {
            log.push(event(EventKind::NodeStarted, Some((id, *iter)), json!({})));
            log.push(event(
                EventKind::NodeCompleted,
                Some((id, *iter)),
                json!({}),
            ));
            let fields = Fields::from([("verdict".to_string(), (*verdict).into())]);
            verdicts.insert((*id).to_string(), fields);
        }
        log.extend_from_slice(regions);
        let run = project(&log).unwrap();
        stall_cause(pipeline, &run, &verdicts, &HashMap::new())
    }

    fn at_lap(region: &str, iter: i64) -> Event {
        let lap = json!({ "loop_node_id": region, "iter": iter, "max_iter": 3 });
        event(EventKind::LoopIterStarted, None, lap)
    }

    const PICK: &str = "{ id: lp, kind: bounded, members: [pick, build], max_iter: 3 }";
    const PICK_EDGES: [&str; 4] = [
        "start -> pick",
        "pick -> build PASS",
        "build -> pick FAIL",
        "build -> end PASS",
    ];

    #[test]
    fn a_loop_whose_lap_leads_nowhere_is_named_with_its_lap() {
        let p = pipeline("pick build", &PICK_EDGES, PICK);
        let laps = [
            ("pick", 1, "PASS"),
            ("build", 1, "FAIL"),
            ("pick", 2, "FAIL"),
        ];
        assert_eq!(
            cause(&p, &[at_lap("lp", 2)], &laps),
            "loop `lp` stopped at lap 2 of 3: nothing starts its next lap or leaves it"
        );
    }

    /// The state of a loop its exit edge left stays open: it is not to blame.
    #[test]
    fn a_loop_its_lap_left_is_not_named() {
        let edges = [
            "start -> pick",
            "pick -> build PASS",
            "build -> pick FAIL",
            "build -> rev PASS",
            "rev -> end",
        ];
        let p = pipeline("pick build rev?", &edges, PICK);
        let laps = [("pick", 1, "PASS"), ("build", 1, "PASS")];
        assert_eq!(
            cause(&p, &[at_lap("lp", 1)], &laps),
            "`rev` starts on demand only: start it to go on"
        );
    }

    #[test]
    fn a_collection_no_barrier_closed_is_named() {
        let region = "{ id: items, kind: collection, members: [item], over: topics }";
        let p = pipeline(
            "gen item sum",
            &["start -> gen", "gen -> item", "item -> sum", "sum -> end"],
            region,
        );
        let open = json!({
            "region_id": "items", "total_items": 2, "entry": "item", "members": ["item"],
        });
        let opened = event(EventKind::CollectionStarted, None, open);
        let laps = [("gen", 1, ""), ("item", 1, ""), ("item", 2, "")];
        assert_eq!(
            cause(&p, &[opened], &laps),
            "collection `items` is still open: nothing closes it after its 2 item(s)"
        );
    }

    #[test]
    fn an_on_demand_node_the_run_reached_is_named_alone() {
        let alone = "`rev` starts on demand only: start it to go on";
        let edges = ["start -> work", "work -> rev", "rev -> end"];
        let p = pipeline("work rev?", &edges, "");
        assert_eq!(cause(&p, &[], &[("work", 1, "")]), alone);

        // What follows it says nothing more, whatever else reached End.
        let edges = [
            "start -> work",
            "work -> rev",
            "rev -> after",
            "after -> end",
            "work -> end",
        ];
        let p = pipeline("work rev? after", &edges, "");
        assert_eq!(cause(&p, &[], &[("work", 1, "")]), alone);
    }

    #[test]
    fn a_node_held_by_an_edge_back_names_the_edge() {
        let edges = [
            "start -> build",
            "build -> check",
            "check -> build",
            "check -> end PASS",
        ];
        let region = "{ id: lp, kind: bounded, members: [build, check], max_iter: 3 }";
        let p = pipeline("build check", &edges, region);
        assert_eq!(
            cause(&p, &[], &[]),
            "`build` never started: it waits for `check`, which runs after it \
             (the edge back `check -> build` has no condition)"
        );

        let p = pipeline(
            "solo",
            &["start -> solo", "solo -> solo", "solo -> end"],
            "",
        );
        assert_eq!(
            cause(&p, &[], &[]),
            "`solo` never started: it waits for itself \
             (the edge back `solo -> solo` has no condition)"
        );
    }

    /// `a` was routed by force to `c`, then said PASS: `b` is not a branch not
    /// taken, and `End` waits for it.
    #[test]
    fn a_node_never_started_is_named_when_end_waits_for_it() {
        let edges = [
            "start -> a",
            "a -> b PASS",
            "a -> c FAIL",
            "b -> then",
            "then -> end",
            "c -> end",
        ];
        let p = pipeline("a b c then", &edges, "");
        assert_eq!(
            cause(&p, &[], &[("a", 1, "PASS"), ("c", 1, "")]),
            "`b` never started, and End waits for it"
        );
    }

    #[test]
    fn a_run_with_none_of_these_says_that_nothing_leads_to_end() {
        let p = pipeline("a b", &["start -> a", "a -> b FAIL", "b -> end"], "");
        assert_eq!(
            cause(&p, &[], &[("a", 1, "PASS")]),
            "no completed node leads to End"
        );
    }

    #[test]
    fn three_causes_are_said_at_most_the_likeliest_first() {
        let edges = [
            "start -> pick",
            "pick -> build PASS",
            "build -> pick FAIL",
            "build -> end PASS",
            "start -> two",
            "two -> end",
            "start -> one",
            "one -> end",
            "start -> held",
            "held -> held",
            "held -> end",
        ];
        let p = pipeline("pick build two? one? held", &edges, PICK);
        assert_eq!(
            cause(&p, &[at_lap("lp", 1)], &[("pick", 1, "FAIL")]),
            "loop `lp` stopped at lap 1 of 3: nothing starts its next lap or leaves it; \
             `two` starts on demand only: start it to go on; \
             `one` starts on demand only: start it to go on"
        );
    }
}
