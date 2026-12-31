//! What a condition read, and whether it can still be read.

use super::*;
use crate::domain::condition;
use crate::domain::edge_router::{deciding_edges, edge_fields};

impl<O: Outputs> Reader<'_, O> {
    /// The value of each field that decided `edge`, in the order its condition names
    /// them. Those of its sisters for an `else`, none for an unconditional edge.
    pub(super) fn values_read(
        &self,
        edge: &EdgeDef,
        judged: &Judged<'_>,
        then: &RunState,
        fields: &HashMap<String, Fields>,
    ) -> Vec<ReadValue> {
        let mut read: Vec<ReadValue> = Vec::new();
        let Some((node, by)) = judged.read else {
            return read;
        };
        let written = fields.get(node).cloned().unwrap_or_default();
        for guard in self.guards(edge, by) {
            let own = edge_fields(&written, guard);
            for field in guard.when.iter().flat_map(condition::fields_read) {
                let value = match field {
                    "iter" => Some(then.delivered_lap(node).to_string()),
                    _ => own.get(field).map(condition::yaml_value_to_display_string),
                };
                if read.iter().all(|r| r.field != field) {
                    let field = field.to_string();
                    read.push(ReadValue { field, value });
                }
            }
        }
        read
    }

    /// The edges whose condition decided `edge`, judged through `by`: itself, or the
    /// edge back of the member that asked for a lap too many.
    fn guards<'e>(&'e self, edge: &'e EdgeDef, by: &'e EdgeDef) -> Vec<&'e EdgeDef> {
        let judged = if edge.limit { by } else { edge };
        let edges = self.pipeline.edges.iter();
        let outgoing: Vec<&EdgeDef> = edges
            .filter(|e| e.source.node == judged.source.node)
            .collect();
        deciding_edges(&outgoing, judged)
    }

    /// Why `edge` can no longer be judged: what its condition read is gone, or the
    /// pipeline changed since. A forced route reads nothing.
    pub(super) fn lost(
        &mut self,
        question: &Question,
        edge: &EdgeDef,
        judged: &Judged<'_>,
        then: &RunState,
        fields: &HashMap<String, Fields>,
    ) -> Option<BranchReason> {
        let decided = matches!(judged.taken, Taken::Yes { forced: false } | Taken::No(_));
        if !decided {
            return None;
        }
        let read_on = judged
            .read
            .map_or(edge.source.node.as_str(), |(node, _)| node);
        if then.forced_routes.contains_key(read_on) {
            return None;
        }
        if self.is_rewritten(question, edge, judged, then) {
            return Some(BranchReason::PipelineChanged);
        }
        let (node, by) = judged.read?;
        let nodes = &self.pipeline.nodes;
        let declared = nodes.iter().find(|n| n.id == node)?.outputs.iter();
        let declared: Vec<String> = declared.map(|port| port.name.clone()).collect();
        let missing = self.outputs.missing(node, then.delivered_lap(node));
        let is_missing = |port: &String| missing.contains(port);
        let written = fields.get(node).cloned().unwrap_or_default();
        for guard in self.guards(edge, by) {
            let own = edge_fields(&written, guard);
            for field in guard.when.iter().flat_map(condition::fields_read) {
                if field == "iter" {
                    continue;
                }
                let named = field.split_once('.').map(|(port, _)| port.to_string());
                let named = named.filter(|port| guard.source.carries(port));
                let ports = named.map_or_else(|| guard.source.ports.clone(), |port| vec![port]);
                let is_read = own.contains_key(field);
                if ports.iter().any(is_missing) || (!is_read && !missing.is_empty()) {
                    return Some(BranchReason::MissingOutput);
                }
                if ports.iter().any(|port| !declared.contains(port)) {
                    return Some(BranchReason::PipelineChanged);
                }
            }
        }
        None
    }

    /// Was `edge` drawn after the Run started?
    pub(super) fn is_new(&self, edge: &EdgeDef) -> bool {
        let frozen = &self.run_state.edges;
        !frozen.is_empty()
            && !frozen.iter().any(|e| {
                e.source_node == edge.source.node
                    && e.target_node == edge.target.node
                    && edge.source.carries(&e.source_port)
            })
    }
}
