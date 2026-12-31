//! The node types ADR-0011 removed, `switch` and `loop`: the editor still opens
//! a pipeline that holds one, a launch refuses it.

use super::definition::PipelineDef;
use super::node::NodeType;

/// Why a launch refuses this pipeline: one sentence per node of a retired type,
/// in file order, naming the node and how to write it today. Empty when it
/// holds none.
pub fn retired_node_refusals(pipeline: &PipelineDef) -> Vec<String> {
    pipeline
        .nodes
        .iter()
        .filter_map(|node| {
            let (retired, today) = match node.node_type {
                NodeType::Switch => (
                    "switch",
                    "Put its conditions on the edges that leave the node before it, \
                     then remove it.",
                ),
                NodeType::Loop => (
                    "loop",
                    "Draw the edge that goes back to the start of the loop, set its number \
                     of laps on the loop, then remove the node.",
                ),
                _ => return None,
            };
            Some(format!(
                "Node \"{}\" has the type \"{retired}\", which no longer exists. {today}",
                node.name
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::pipeline::parse_pipeline;
    use pretty_assertions::assert_eq;

    const SWITCH: &str = "  - { id: n1, name: Route it, type: switch, inputs: [{ name: in }], \
                          outputs: [{ name: high }, { name: default }] }\n";
    const LOOP: &str = "  - { id: n2, name: Laps, type: loop, max_iter: 2, \
                        inputs: [{ name: in }, { name: break }], outputs: [{ name: body }, { name: done }] }\n";
    const SWITCH_REFUSED: &str = "Node \"Route it\" has the type \"switch\", which no longer \
                                  exists. Put its conditions on the edges that leave the node \
                                  before it, then remove it.";
    const LOOP_REFUSED: &str = "Node \"Laps\" has the type \"loop\", which no longer exists. \
                                Draw the edge that goes back to the start of the loop, set its \
                                number of laps on the loop, then remove the node.";

    fn refusals(nodes: &str, rest: &str) -> Vec<String> {
        let yaml = format!(
            r#"name: p
version: "1.0"
nodes:
  - {{ id: start, name: Start, type: start, outputs: [{{ name: user_prompt }}] }}
{nodes}  - {{ id: end, name: End, type: end, inputs: [{{ name: result }}] }}
{rest}"#
        );
        retired_node_refusals(&parse_pipeline(&yaml).unwrap().pipeline)
    }

    #[test]
    fn a_retired_node_is_named_with_the_way_to_write_it_today() {
        assert_eq!(refusals(SWITCH, "edges: []\n"), [SWITCH_REFUSED]);
        assert_eq!(refusals(LOOP, "edges: []\n"), [LOOP_REFUSED]);
    }

    #[test]
    fn several_retired_nodes_are_all_named_in_file_order() {
        let nodes = format!("{LOOP}{SWITCH}");
        assert_eq!(
            refusals(&nodes, "edges: []\n"),
            [LOOP_REFUSED, SWITCH_REFUSED]
        );
    }

    #[test]
    fn conditions_on_edges_and_a_named_loop_are_not_refused() {
        let nodes = "  - { id: a, name: switch, type: agent, inputs: [{ name: in }], outputs: [{ name: out, frontmatter: { verdict: { type: string } } }] }\n";
        let rest = r#"edges:
  - { source: { node: start, port: user_prompt }, target: { node: a, port: in } }
  - { source: { node: a, port: out }, target: { node: a, port: in }, when: { verdict: { eq: fail } } }
  - { source: { node: a, port: out }, target: { node: end, port: result }, when: { verdict: { eq: pass } } }
loops:
  - { id: laps, kind: bounded, max_iter: 2, members: [a] }
"#;
        assert_eq!(refusals(nodes, rest), Vec::<String>::new());
    }
}
