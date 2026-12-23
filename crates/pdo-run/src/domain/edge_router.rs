//! Conditional routing on edges (ADR-0011).
//!
//! When an artifact leaves a producing node's output port, **every** outgoing
//! edge whose `when:` clause is satisfied fires — multi-match fan-out, no
//! first-match ordering. An `else` edge fires iff **no sibling edge on the same
//! source port** matched. An edge with neither `when:` nor `else` is
//! unconditional and always fires.
//!
//! An edge may carry SEVERAL output ports of its source (ADR-0073 / #843) and is
//! still one edge here: it appears at most once in the fired set, and its verdict
//! settles every port it carries — so a match suppresses an `else` on any of
//! them, and a multi-port `else` fires iff none of its own ports routed.
//!
//! Reuses the mechanical predicate evaluator in [`crate::domain::condition`] (ADR-0002):
//! conditions reference only `iter`, the source node's frontmatter fields, and
//! pipeline variables — never an LLM-router. A clause on a multi-port edge names
//! WHICH carried output it reads by qualifying the field (`spec.ready`); the
//! producer's frontmatter map carries both spellings (see
//! `resolve_source_frontmatter`).
//!
//! Each edge is judged on ITS OWN view of that map ([`edge_fields`]): a bare
//! field name (`verdict`) reads first the outputs the edge carries, its primary
//! port first, then its next carried ports in the edge's order; only when none of
//! them holds the field does it fall back to the merged view of the node's other
//! outputs (last declared wins), so a pipeline whose clause names a field only a
//! non-carried output holds keeps its branch. A qualified name is unchanged.

use std::collections::HashMap;

use crate::domain::condition;
use pdo_pipeline::domain::pipeline::EdgeDef;

/// Returns the subset of `outgoing` edges that fire for the producing node,
/// in input order. `outgoing` must be exactly the edges whose `source.node` is
/// the producing node.
pub fn fired_edges<'a>(
    outgoing: &'a [&'a EdgeDef],
    frontmatter: &HashMap<String, serde_yaml::Value>,
    vars: &HashMap<String, serde_yaml::Value>,
    iter: i64,
) -> Vec<&'a EdgeDef> {
    // Evaluate each guard once and cache it: the `else` rule needs the whole
    // port's verdict, so a single pass would re-evaluate predicates.
    let mut guard_matched: Vec<bool> = Vec::with_capacity(outgoing.len());
    let mut matched_ports: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for edge in outgoing {
        let matched = edge.when.as_ref().is_some_and(|when| {
            let ctx = condition::EvalContext::new(iter)
                .with_fields(edge_fields(frontmatter, edge))
                .with_variables(vars.clone());
            condition::evaluate_with_iter(when, &ctx)
        });
        if matched {
            // A multi-port edge (ADR-0073) settles the verdict for EVERY port it
            // carries: it is one edge, one firing. So each carried port counts as
            // matched, and an `else` sibling on any of them is suppressed.
            for port in &edge.source.ports {
                matched_ports.insert(port.as_str());
            }
        }
        guard_matched.push(matched);
    }

    let mut fired = Vec::new();
    for (edge, &matched) in outgoing.iter().zip(&guard_matched) {
        let fires = if edge.when.is_some() {
            matched
        } else if edge.is_else {
            // Symmetrically: a fallback edge fires iff NONE of the ports it
            // carries saw a sibling match. One carried port already routed is
            // enough to make it a non-default path.
            !edge
                .source
                .ports
                .iter()
                .any(|p| matched_ports.contains(p.as_str()))
        } else {
            true
        };
        if fires {
            fired.push(*edge);
        }
    }
    fired
}

/// The fields a `when:` on `edge` reads: the producer's `frontmatter` map (bare
/// merged keys plus `port.field` keys, see `resolve_source_frontmatter`) with
/// every bare key that an output CARRIED by `edge` holds rebound to that
/// output's value, the edge's primary port winning a tie. A bare key no carried
/// output holds keeps its merged value; qualified keys, `iter` and variables are
/// untouched.
pub(crate) fn edge_fields(
    frontmatter: &HashMap<String, serde_yaml::Value>,
    edge: &EdgeDef,
) -> HashMap<String, serde_yaml::Value> {
    let mut fields = frontmatter.clone();
    // Reverse edge order: the primary port is written last, so it wins.
    for port in edge.source.ports.iter().rev() {
        let prefix = format!("{port}.");
        for (key, value) in frontmatter {
            if let Some(bare) = key.strip_prefix(&prefix) {
                fields.insert(bare.to_string(), value.clone());
            }
        }
    }
    fields
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    /// The targets that fire, for edges written `<ports> <target> [<clause> | else]`, on lap 3
    /// with `$bar` at 5.
    fn fired(edges: &[&str], fields: &str) -> String {
        let edge = |text: &&str| {
            let mut words = text.splitn(3, ' ');
            let (ports, target) = (words.next().unwrap(), words.next().unwrap());
            let guard = match words.next() {
                None => String::new(),
                Some("else") => ", else: true".to_string(),
                Some(clause) => format!(", when: {clause}"),
            };
            let ports = ports.replace('+', ", ");
            serde_yaml::from_str(&format!(
                "{{source: {{node: p, ports: [{ports}]}}, target: {{node: {target}, port: in}}{guard}}}"
            ))
            .unwrap_or_else(|e| panic!("{text}: {e}"))
        };
        let edges: Vec<EdgeDef> = edges.iter().map(edge).collect();
        let fields = serde_yaml::from_str(fields).unwrap();
        let vars = HashMap::from([("bar".to_string(), 5.into())]);
        let fired = fired_edges(&edges.iter().collect::<Vec<_>>(), &fields, &vars, 3)
            .iter()
            .map(|e| e.target.node.clone())
            .collect::<Vec<_>>();
        fired.join(" ")
    }

    #[test]
    fn the_edges_that_fire() {
        let one: &[&str] = &["out a"];
        assert_eq!(fired(one, "{}"), "a");
        // Every edge that matches, in their order, and the ones without a guard.
        let many: &[&str] = &[
            "out hotfix {severity: {eq: high}}",
            "out always",
            "out audit {security: {eq: true}}",
            "out other else",
        ];
        assert_eq!(
            fired(many, "{severity: high, security: true}"),
            "hotfix always audit"
        );
        assert_eq!(fired(many, "{severity: high}"), "hotfix always");
        assert_eq!(fired(many, "{}"), "always other");
        // `else` looks at the edges of its own port.
        let ports: &[&str] = &["a x {ok: {eq: true}}", "b y else", "a z else"];
        assert_eq!(fired(ports, "{ok: true}"), "x y");
        assert_eq!(fired(ports, "{ok: false}"), "y z");
        // The lap and the variables.
        let laps: &[&str] = &["out a {iter: {gte: 3}}", "out b {iter: {gte: $bar}}"];
        assert_eq!(fired(laps, "{}"), "a");
    }

    /// An edge that carries several ports is one edge: it fires once, for all of them (ADR-0073).
    #[test]
    fn an_edge_that_carries_several_ports() {
        assert_eq!(fired(&["out+spec a"], "{}"), "a");
        // Its clause reads the port it names.
        let fields = "{out.ready: false, spec.ready: true, ready: false}";
        let read =
            |clause: &str| fired(&[&format!("out+spec a {{{clause}: {{eq: true}}}}")], fields);
        assert_eq!(
            [read("spec.ready"), read("out.ready"), read("ready")],
            ["a", "", ""]
        );
        // A match settles each port it carries; an `else` needs all of its own unsettled.
        let edges: &[&str] = &[
            "out+spec a {ok: {eq: true}}",
            "spec b else",
            "notes+spec c else",
            "notes d else",
        ];
        assert_eq!(fired(edges, "{ok: true}"), "a d");
        assert_eq!(fired(edges, "{}"), "b c d");
    }
}
