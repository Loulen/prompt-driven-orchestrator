//! A collection holds one node (ADR-0026): the editor still opens a pipeline
//! whose collection holds several, a launch refuses it.

use super::definition::{LoopKind, PipelineDef};

/// Why a launch refuses this pipeline: one sentence per collection of several
/// nodes, in file order, naming the collection and its nodes. Empty when it
/// holds none. A member that names no node is left to
/// [`dangling_edge_references`](super::dangling_edge_references).
pub fn multi_node_collection_refusals(pipeline: &PipelineDef) -> Vec<String> {
    pipeline
        .loops
        .iter()
        .filter(|region| region.kind == LoopKind::Collection)
        .filter_map(|region| {
            let mut ids: Vec<&str> = Vec::new();
            let mut names: Vec<String> = Vec::new();
            for member in &region.members {
                let Some(node) = pipeline.nodes.iter().find(|node| node.id == *member) else {
                    continue;
                };
                if !ids.contains(&node.id.as_str()) {
                    ids.push(&node.id);
                    names.push(format!("\"{}\"", node.name));
                }
            }
            (names.len() > 1).then(|| {
                format!(
                    "Collection \"{}\" holds several nodes: {}. A collection holds one node.",
                    region.id,
                    names.join(", ")
                )
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::pipeline::parse_pipeline;
    use pretty_assertions::assert_eq;

    /// The refusals of a pipeline of three nodes in a row, `n1` (`Do work`),
    /// `n2` (`Check it`) and `n3` (`Publish`), with these `loops`.
    fn refusals(loops: &str) -> Vec<String> {
        let yaml = format!(
            r#"name: p
version: "1.0"
nodes:
  - {{ id: start, name: Start, type: start, outputs: [{{ name: user_prompt }}] }}
  - {{ id: n1, name: Do work, type: agent, inputs: [{{ name: in }}], outputs: [{{ name: out }}] }}
  - {{ id: n2, name: Check it, type: agent, inputs: [{{ name: in }}], outputs: [{{ name: out }}] }}
  - {{ id: n3, name: Publish, type: agent, inputs: [{{ name: in }}], outputs: [{{ name: out }}] }}
  - {{ id: end, name: End, type: end, inputs: [{{ name: result }}] }}
edges:
  - {{ source: {{ node: start, port: user_prompt }}, target: {{ node: n1, port: in }} }}
  - {{ source: {{ node: n1, port: out }}, target: {{ node: n2, port: in }} }}
  - {{ source: {{ node: n2, port: out }}, target: {{ node: n3, port: in }} }}
  - {{ source: {{ node: n3, port: out }}, target: {{ node: end, port: result }} }}
loops:
{loops}"#
        );
        multi_node_collection_refusals(&parse_pipeline(&yaml).unwrap().pipeline)
    }

    #[test]
    fn a_collection_of_several_nodes_is_named_with_its_nodes() {
        assert_eq!(
            refusals("  - { id: fan, kind: collection, over: items, members: [n1, n2] }\n"),
            [
                "Collection \"fan\" holds several nodes: \"Do work\", \"Check it\". \
              A collection holds one node."
            ]
        );
    }

    #[test]
    fn several_such_collections_are_all_named_in_file_order() {
        assert_eq!(
            refusals(
                "  - { id: second, kind: collection, over: items, members: [n3, n2] }\n  \
                   - { id: first, kind: collection, over: items, members: [n1, n2, n3] }\n"
            ),
            [
                "Collection \"second\" holds several nodes: \"Publish\", \"Check it\". \
                 A collection holds one node.",
                "Collection \"first\" holds several nodes: \"Do work\", \"Check it\", \
                 \"Publish\". A collection holds one node.",
            ]
        );
    }

    #[test]
    fn one_node_collections_and_a_bounded_loop_of_two_nodes_are_not_refused() {
        for loops in [
            "  - { id: fan, kind: collection, over: items, members: [n1] }\n",
            "  - { id: first, kind: collection, over: items, members: [n1] }\n  \
               - { id: second, kind: collection, over: items, members: [n2] }\n",
            "  - { id: laps, kind: bounded, max_iter: 2, members: [n1, n2] }\n",
        ] {
            assert_eq!(refusals(loops), Vec::<String>::new(), "{loops}");
        }
    }

    #[test]
    fn a_node_listed_twice_and_a_member_that_names_no_node_count_for_nothing() {
        for members in ["[n1, n1]", "[n1, ghost]"] {
            let loops =
                format!("  - {{ id: fan, kind: collection, over: items, members: {members} }}\n");
            assert_eq!(refusals(&loops), Vec::<String>::new(), "{members}");
        }
    }
}
