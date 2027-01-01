//! The "limit reached" edge of a bounded loop (`limit: true`, ADR
//! draft-suite-limite-atteinte): which loop it speaks for, and what the editor
//! shows, and a launch refuses, when it is written where it means nothing.

use super::definition::{LoopKind, LoopRegion, PipelineDef};
use super::edge::EdgeDef;

/// The bounded loop a `limit: true` edge leaves: the one its source is a member of
/// and its target is not, the innermost when loops are nested. `None` for any other
/// edge, and for one that leaves no bounded loop.
pub fn limited_loop<'a>(pipeline: &'a PipelineDef, edge: &EdgeDef) -> Option<&'a LoopRegion> {
    let is_member = |region: &LoopRegion, id: &str| region.members.iter().any(|m| m == id);
    let loops = pipeline.loops.iter();
    loops
        .filter(|_| edge.limit)
        .filter(|region| region.kind == LoopKind::Bounded)
        .filter(|region| is_member(region, &edge.source.node))
        .filter(|region| !is_member(region, &edge.target.node))
        .min_by_key(|region| region.members.len())
}

/// The "limit reached" edge of the bounded loop `region`, the first one when a
/// pipeline the launch would refuse has several.
pub fn limit_edge_of<'a>(pipeline: &'a PipelineDef, region: &LoopRegion) -> Option<&'a EdgeDef> {
    limit_edges_of(pipeline, region).next()
}

fn limit_edges_of<'a, 'r>(
    pipeline: &'a PipelineDef,
    region: &'r LoopRegion,
) -> impl Iterator<Item = &'a EdgeDef> + use<'a, 'r> {
    let edges = pipeline.edges.iter();
    edges.filter(|edge| limited_loop(pipeline, edge).is_some_and(|r| r.id == region.id))
}

/// What is wrong with the `limit: true` edges of this pipeline, one sentence per
/// mistake: an edge that leaves no bounded loop, one that carries a condition, a
/// loop with several. The editor shows them, a launch refuses the pipeline with the
/// same words. Read it once the loops a cycle is born with are in `pipeline.loops`.
pub fn limit_edge_errors(pipeline: &PipelineDef) -> Vec<String> {
    let edges = pipeline.edges.iter().filter(|edge| edge.limit);
    let misused = edges.flat_map(|edge| {
        let edge_name = format!("The \"limit reached\" edge {}", from_to(pipeline, edge));
        let outside = limited_loop(pipeline, edge).is_none().then(|| {
            format!(
                "{edge_name} does not leave a bounded loop. Draw it from a node of a loop to \
                 a node outside that loop, or to End."
            )
        });
        let conditional = (edge.when.is_some() || edge.is_else).then(|| {
            format!("{edge_name} has a condition and takes none. Remove its `when` or its `else`.")
        });
        outside.into_iter().chain(conditional)
    });
    let crowded = pipeline.loops.iter().filter_map(|region| {
        let edges: Vec<String> = limit_edges_of(pipeline, region)
            .map(|edge| from_to(pipeline, edge))
            .collect();
        (edges.len() > 1).then(|| {
            format!(
                "The loop \"{}\" has {} \"limit reached\" edges and takes one at most: {}. \
                 Remove all but one.",
                region.id,
                edges.len(),
                edges.join(", ")
            )
        })
    });
    misused.chain(crowded).collect()
}

/// `from "Tester" to "Ask a person"`: an edge by the names the canvas shows.
fn from_to(pipeline: &PipelineDef, edge: &EdgeDef) -> String {
    let name = |id: &str| {
        let node = pipeline.nodes.iter().find(|n| n.id == id);
        node.map(|n| n.name.clone())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| id.to_string())
    };
    format!(
        "from \"{}\" to \"{}\"",
        name(&edge.source.node),
        name(&edge.target.node)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::pipeline::{parse_pipeline, ParseResult};
    use pretty_assertions::assert_eq;

    /// `impl -> test`, back on FAIL, `ship` on PASS, and `ask`; `extra` is appended
    /// to the edges.
    fn parsed(extra: &str) -> ParseResult {
        let yaml = format!(
            r#"name: p
version: "1.0"
nodes:
  - {{ id: start, name: Start, type: start, outputs: [{{ name: user_prompt }}] }}
  - {{ id: impl, name: Implementer, type: agent, outputs: [{{ name: code }}] }}
  - {{ id: test, name: Tester, type: agent, outputs: [{{ name: review }}] }}
  - {{ id: ship, name: Ship, type: agent, outputs: [{{ name: out }}] }}
  - {{ id: ask, name: Ask a person, type: agent, outputs: [{{ name: out }}] }}
  - {{ id: end, name: End, type: end, inputs: [{{ name: result }}] }}
edges:
  - {{ source: {{ node: start, port: user_prompt }}, target: {{ node: impl, port: in }} }}
  - {{ source: {{ node: impl, port: code }}, target: {{ node: test, port: code }} }}
  - {{ source: {{ node: test, port: review }}, target: {{ node: impl, port: review }}, when: {{ verdict: {{ eq: FAIL }} }} }}
  - {{ source: {{ node: test, port: review }}, target: {{ node: ship, port: in }}, when: {{ verdict: {{ eq: PASS }} }} }}
  - {{ source: {{ node: ship, port: out }}, target: {{ node: end, port: result }} }}
  - {{ source: {{ node: ask, port: out }}, target: {{ node: end, port: result }} }}
{extra}loops:
  - {{ id: laps, kind: bounded, max_iter: 2, members: [impl, test] }}
"#
        );
        parse_pipeline(&yaml).unwrap()
    }

    fn limit(from: &str, to: &str, more: &str) -> String {
        let out = match from {
            "impl" => "code",
            "test" => "review",
            _ => "out",
        };
        let into = if to == "end" { "result" } else { "in" };
        format!(
            "  - {{ source: {{ node: {from}, port: {out} }}, target: {{ node: {to}, port: {into} }}, \
             limit: true{more} }}\n"
        )
    }

    /// The errors of a pipeline, which its parse also hands to the editor.
    fn errors(extra: &str) -> Vec<String> {
        let result = parsed(extra);
        let errors = limit_edge_errors(&result.pipeline);
        let shown: Vec<String> = result.diagnostics.into_iter().map(|d| d.message).collect();
        for error in &errors {
            assert!(shown.contains(error), "not shown: {error}\n{shown:?}");
        }
        errors
    }

    #[test]
    fn one_edge_out_of_a_loop_to_a_node_or_to_end_is_right() {
        for (from, to) in [("test", "ask"), ("impl", "ask"), ("test", "end")] {
            let extra = limit(from, to, "");
            assert_eq!(errors(&extra), Vec::<String>::new(), "{from} -> {to}");
            let pipeline = parsed(&extra).pipeline;
            let edge = limit_edge_of(&pipeline, &pipeline.loops[0]).unwrap();
            assert_eq!((edge.source.node.as_str(), edge.limit), (from, true));
        }
    }

    #[test]
    fn a_second_one_in_the_same_loop_is_an_error() {
        let two = limit("test", "ask", "") + &limit("impl", "end", "");
        assert_eq!(
            errors(&two),
            [
                "The loop \"laps\" has 2 \"limit reached\" edges and takes one at most: from \
                 \"Tester\" to \"Ask a person\", from \"Implementer\" to \"End\". Remove all but \
                 one."
            ]
        );
    }

    #[test]
    fn one_that_leaves_no_bounded_loop_is_an_error() {
        for (from, to, names) in [
            ("ship", "ask", "from \"Ship\" to \"Ask a person\""),
            ("impl", "test", "from \"Implementer\" to \"Tester\""),
        ] {
            assert_eq!(
                errors(&limit(from, to, "")),
                [format!(
                    "The \"limit reached\" edge {names} does not leave a bounded loop. Draw it \
                     from a node of a loop to a node outside that loop, or to End."
                )]
            );
        }
    }

    #[test]
    fn one_with_a_condition_is_an_error() {
        for more in [", when: { iter: { gte: 2 } }", ", else: true"] {
            assert_eq!(
                errors(&limit("test", "ask", more)),
                [
                    "The \"limit reached\" edge from \"Tester\" to \"Ask a person\" has a \
                     condition and takes none. Remove its `when` or its `else`."
                ]
            );
        }
    }

    /// The loop a cycle is born with counts as one written by hand.
    #[test]
    fn a_loop_the_parse_adds_takes_one_too() {
        let yaml = "name: p\nnodes:\n\
            \x20 - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }\n\
            \x20 - { id: a, name: A, type: agent, outputs: [{ name: out }] }\n\
            \x20 - { id: end, name: End, type: end, inputs: [{ name: result }] }\n\
            edges:\n\
            \x20 - { source: { node: start, port: user_prompt }, target: { node: a, port: in } }\n\
            \x20 - { source: { node: a, port: out }, target: { node: a, port: again }, when: { ok: { eq: false } } }\n\
            \x20 - { source: { node: a, port: out }, target: { node: end, port: result }, limit: true }\n";
        let result = parse_pipeline(yaml).unwrap();
        assert_eq!(limit_edge_errors(&result.pipeline), Vec::<String>::new());
        let messages: Vec<_> = result.diagnostics.iter().map(|d| &d.message).collect();
        assert!(messages.is_empty(), "{messages:?}");
    }

    /// The edge leaves the inner loop, though the outer one holds both its ends.
    #[test]
    fn a_nested_loop_is_the_one_it_leaves() {
        let mut pipeline = parsed(&limit("test", "ask", "")).pipeline;
        let mut outer = pipeline.loops[0].clone();
        outer.id = "outer".into();
        outer.members.push("ask".into());
        pipeline.loops.insert(0, outer);
        let edge = pipeline.edges.iter().find(|e| e.limit).unwrap();
        assert_eq!(limited_loop(&pipeline, edge).unwrap().id, "laps");
        assert_eq!(limit_edge_errors(&pipeline), Vec::<String>::new());
    }

    #[test]
    fn it_is_written_back_as_it_was_read() {
        let pipeline = parsed(&limit("test", "ask", "")).pipeline;
        let yaml = serde_yaml::to_string(&pipeline).unwrap();
        assert_eq!(yaml.matches("limit: true").count(), 1, "{yaml}");
        assert!(!yaml.contains("limit: false"), "{yaml}");
    }
}
