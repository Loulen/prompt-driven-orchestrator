//! Whether a Run can reach End: a pipeline whose edges lead from nothing that
//! starts a Run to End still saves and launches (such a Run stops once nothing
//! is left to run, CORE-46), but the editor warns about it (CORE-287).

use std::collections::{HashSet, VecDeque};

use super::definition::PipelineDef;
use super::node::NodeType;
use super::start::{run_seeds, start_leads_nowhere};

/// Why a Run of this pipeline never reaches End, and the gesture that fixes it.
pub const END_UNREACHABLE: &str =
    "No path leads to End, so a Run of this pipeline never reaches End and stops only once \
     nothing is left to run: draw an edge to End from the node whose output is the result";

/// [`END_UNREACHABLE`] when no edge path leads from what starts a Run (Start,
/// a root, an on-demand node) to End, or `None` when one does.
///
/// Every edge counts, conditional `when:` edges and loop back-edges included:
/// this is a static check of the wiring, not of the routing a Run will take.
/// `None` as well when nothing starts at all ([`start_leads_nowhere`] says it,
/// one warning rather than two) and when the pipeline has no Start or no End
/// (the parse refuses those itself). An edge naming an unknown node leads
/// nowhere; `dangling_edge_references` reports it.
pub fn end_unreachable(pipeline: &PipelineDef) -> Option<&'static str> {
    let end = pipeline
        .nodes
        .iter()
        .find(|n| n.node_type == NodeType::End)?;
    let has_start = pipeline
        .nodes
        .iter()
        .any(|n| n.node_type == NodeType::Start);
    if !has_start || start_leads_nowhere(pipeline).is_some() {
        return None;
    }
    let mut visited: HashSet<&str> = HashSet::new();
    let mut queue: VecDeque<&str> = VecDeque::new();
    for seed in run_seeds(pipeline) {
        if visited.insert(seed.id.as_str()) {
            queue.push_back(seed.id.as_str());
        }
    }
    while let Some(node) = queue.pop_front() {
        for edge in pipeline.edges.iter().filter(|e| e.source.node == node) {
            let target = edge.target.node.as_str();
            if visited.insert(target) {
                queue.push_back(target);
            }
        }
    }
    (!visited.contains(end.id.as_str())).then_some(END_UNREACHABLE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::pipeline::{parse_pipeline, Severity, START_LEADS_NOWHERE};

    const MARKERS: &str = r#"
name: p
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: end
    name: End
    type: end
    inputs:
      - name: result
"#;

    fn agent(id: &str, on_demand: bool) -> String {
        let on_demand = if on_demand {
            "    on_demand: true\n"
        } else {
            ""
        };
        format!(
            "  - id: {id}\n    name: {id}\n    type: agent\n{on_demand}    inputs:\n      - name: in\n    outputs:\n      - name: out\n"
        )
    }

    fn edge(from: &str, to: &str) -> String {
        let (sp, tp) = (port_out(from), port_in(to));
        format!("  - source: {{ node: {from}, port: {sp} }}\n    target: {{ node: {to}, port: {tp} }}\n")
    }

    fn port_out(node: &str) -> &'static str {
        if node == "start" {
            "user_prompt"
        } else {
            "out"
        }
    }

    fn port_in(node: &str) -> &'static str {
        if node == "end" {
            "result"
        } else {
            "in"
        }
    }

    fn yaml(nodes: &[String], edges: &[String]) -> String {
        let edges = if edges.is_empty() {
            " []\n".to_string()
        } else {
            format!("\n{}", edges.concat())
        };
        format!("{MARKERS}{}edges:{edges}", nodes.concat())
    }

    fn check(nodes: &[String], edges: &[String]) -> Option<&'static str> {
        end_unreachable(&parse_pipeline(&yaml(nodes, edges)).unwrap().pipeline)
    }

    #[test]
    fn a_node_with_no_way_out_leaves_end_unreachable() {
        let warned = check(&[agent("a", false)], &[edge("start", "a")]);
        assert_eq!(warned, Some(END_UNREACHABLE));
        assert!(END_UNREACHABLE.starts_with("No path leads to End"));
    }

    #[test]
    fn a_path_through_a_node_or_straight_from_start_reaches_end() {
        let through = [edge("start", "a"), edge("a", "end")];
        assert_eq!(check(&[agent("a", false)], &through), None);
        assert_eq!(check(&[], &[edge("start", "end")]), None);
    }

    #[test]
    fn conditional_and_back_edges_count() {
        let edges = [
            edge("start", "impl"),
            edge("impl", "tester"),
            edge("tester", "impl").replace(
                "\n    target",
                "\n    when: { verdict: { eq: fail } }\n    target",
            ),
            edge("tester", "end").replace(
                "\n    target",
                "\n    when: { verdict: { eq: pass } }\n    target",
            ),
        ];
        assert!(edges[3].contains("when:"), "precondition: conditional edge");
        assert_eq!(
            check(&[agent("impl", false), agent("tester", false)], &edges),
            None
        );
    }

    #[test]
    fn a_root_reaches_end_where_start_does_not() {
        let nodes = [agent("a", false), agent("b", false)];
        assert_eq!(check(&nodes, &[edge("start", "a"), edge("b", "end")]), None);
    }

    #[test]
    fn an_on_demand_node_in_a_cycle_reaches_end() {
        let nodes = [agent("a", false), agent("c", true), agent("x", false)];
        let edges = [
            edge("start", "a"),
            edge("c", "x"),
            edge("x", "c"),
            edge("c", "end"),
        ];
        assert_eq!(check(&nodes, &edges), None);
    }

    #[test]
    fn a_cycle_nothing_starts_does_not_reach_end_for_the_run() {
        let nodes = [agent("a", false), agent("b", false), agent("c", false)];
        let edges = [
            edge("start", "a"),
            edge("b", "c"),
            edge("c", "b"),
            edge("b", "end"),
        ];
        assert_eq!(check(&nodes, &edges), Some(END_UNREACHABLE));
    }

    #[test]
    fn start_and_end_alone_say_only_that_nothing_starts() {
        assert_eq!(check(&[], &[]), None);
        let diagnostics = parse_pipeline(&yaml(&[], &[])).unwrap().diagnostics;
        let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(messages, vec![START_LEADS_NOWHERE]);
    }

    #[test]
    fn an_edge_to_an_unknown_node_leads_nowhere() {
        let mut p = parse_pipeline(&yaml(&[agent("a", false)], &[edge("start", "a")]))
            .unwrap()
            .pipeline;
        let mut ghost = p.edges[0].clone();
        ghost.source.node = "a".into();
        ghost.target.node = "ghost".into();
        p.edges.push(ghost);
        assert_eq!(end_unreachable(&p), Some(END_UNREACHABLE));
    }

    #[test]
    fn the_parse_warns_once_and_still_accepts_the_pipeline() {
        let result = parse_pipeline(&yaml(&[agent("a", false)], &[edge("start", "a")])).unwrap();
        let warnings: Vec<_> = result
            .diagnostics
            .iter()
            .filter(|d| d.message == END_UNREACHABLE)
            .collect();
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].severity, Severity::Warning);
    }
}
