//! What the scheduler reads off the blackboard: a Run's variables and its
//! producers' frontmatter; the switch pass-through; a collection's items.

use std::collections::HashMap;

use crate::application::node::spawn::SpawnContext;
use crate::domain::blackboard;
use crate::domain::{event, state};
use pdo_pipeline::domain::pipeline;

/// Deposits one `_item.md` per lap under the collection entry's artifact dir
/// (ADR-0011): `<artifacts>/<entry>/iter-N/_item.md` with `item / iter / total`
/// frontmatter, so each spawned lap reads its own item.
pub fn deposit_collection_items(
    artifacts_dir: &std::path::Path,
    entry_node_id: &str,
    items: &[serde_yaml::Value],
) {
    for (i, item) in items.iter().enumerate() {
        let iter_num = (i + 1) as i64;
        let item_dir = artifacts_dir
            .join(entry_node_id)
            .join(format!("iter-{iter_num}"));
        let _ = std::fs::create_dir_all(&item_dir);
        let item_str = serde_yaml::to_string(item).unwrap_or_else(|_| format!("{item:?}"));
        let content = format!(
            "---\nitem: {}\niter: {}\ntotal: {}\n---\n\n{}",
            item_str.trim(),
            iter_num,
            items.len(),
            item_str.trim()
        );
        let _ = std::fs::write(item_dir.join(blackboard::ITEM_FILE), content);
    }
}

pub fn resolve_run_variables(
    pipeline: &pipeline::PipelineDef,
    events: &[event::Event],
) -> HashMap<String, serde_yaml::Value> {
    let mut resolved_vars = pipeline.variable_defaults();
    resolved_vars.extend(launch_variables(events));
    resolved_vars
}

/// The values the Run was launched with, which win over the pipeline's defaults.
pub fn launch_variables(events: &[event::Event]) -> HashMap<String, serde_yaml::Value> {
    events
        .first()
        .and_then(|e| e.payload.as_ref())
        .and_then(|payload| payload.get("variables"))
        .and_then(|vars| serde_json::from_value(vars.clone()).ok())
        .unwrap_or_default()
}

pub fn passthrough_switch_artifact(
    ctx: &SpawnContext<'_>,
    switch_node_id: &str,
    chosen_branch: &str,
    source_iter: i64,
) {
    let in_edge = ctx
        .pipeline
        .edges
        .iter()
        .find(|e| e.target.node == switch_node_id && e.target.port == "in");
    let Some(in_edge) = in_edge else { return };

    let src_path = blackboard::artifact_path(
        ctx.artifacts_dir,
        &in_edge.source.node,
        source_iter,
        in_edge.source.port(),
    );
    if !src_path.exists() {
        return;
    }

    let dst_path = blackboard::artifact_path(ctx.artifacts_dir, switch_node_id, 1, chosen_branch);
    if let Some(parent) = dst_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::copy(&src_path, &dst_path);
}

/// The evaluation context a completed node's outgoing `when:` clauses read.
///
/// Every declared output port contributes its frontmatter TWICE:
///
///  - under the bare field name (`verdict`), the merged, last-port-wins view. It
///    is only the FALLBACK of an unqualified clause: `edge_router::edge_fields`
///    rebinds a bare key to the value of an output the edge carries, and keeps
///    the merged one only when no carried output holds the field;
///  - under the port-qualified name (`review.verdict`), so a multi-port edge can
///    say WHICH carried output a condition reads (ADR-0073 §3 / #843). The
///    frontend writes the qualified spelling as soon as an edge carries two
///    ports, and the bare one while it carries one — which is why a single-port
///    pipeline keeps evaluating exactly as before.
///
/// A port whose name already contains a `.` would produce an ambiguous qualified
/// key; that is harmless here (the bare key is still read) and the panel
/// never offers such a name.
pub fn resolve_source_frontmatter(
    pipeline: &pipeline::PipelineDef,
    completed_node_id: &str,
    iter: i64,
    artifacts_dir: &std::path::Path,
) -> HashMap<String, serde_yaml::Value> {
    let node = match pipeline.nodes.iter().find(|n| n.id == completed_node_id) {
        Some(n) => n,
        None => return HashMap::new(),
    };

    let mut fields = HashMap::new();
    // Only the outputs: a live artifact's frontmatter never steers an edge
    // (ADR-0089).
    for port in &node.outputs {
        let artifact_path =
            blackboard::artifact_path(artifacts_dir, completed_node_id, iter, &port.name);
        if let Ok(port_fields) =
            pdo_pipeline::adapters::frontmatter_file::parse_frontmatter_from_file(&artifact_path)
        {
            for (k, v) in port_fields {
                fields.insert(format!("{}.{k}", port.name), v.clone());
                fields.insert(k, v);
            }
        }
    }
    fields
}

/// Output frontmatter of every source in `source_iters` (source node id -> the
/// iteration the consumer reads, e.g.
/// [`input_resolution::resolved_source_iters`]: the latest completed one, never
/// a running or failed later attempt), read at that iteration. Feeds
/// [`input_resolution::absent_sources`], which judges whether each source's
/// edge into the consumer fired (ADR-0082). `Start` is left out.
///
/// [`input_resolution::resolved_source_iters`]: crate::domain::input_resolution::resolved_source_iters
/// [`input_resolution::absent_sources`]: crate::domain::input_resolution::absent_sources
pub fn incoming_frontmatter(
    pipeline: &pipeline::PipelineDef,
    source_iters: &HashMap<String, i64>,
    artifacts_dir: &std::path::Path,
) -> HashMap<String, HashMap<String, serde_yaml::Value>> {
    source_iters
        .iter()
        .filter(|(src, _)| {
            !pipeline
                .nodes
                .iter()
                .any(|n| &n.id == *src && n.node_type == pipeline::NodeType::Start)
        })
        .map(|(src, iter)| {
            let fm = resolve_source_frontmatter(pipeline, src, *iter, artifacts_dir);
            (src.clone(), fm)
        })
        .collect()
}

/// Output frontmatter of every settled node in `run_state`, keyed by node id.
/// Feeds convergence suppression (ADR-0011) so a convergence node does not stall on a branch
/// an upstream conditional/`else` edge permanently suppressed.
pub fn resolve_completed_frontmatter(
    pipeline: &pipeline::PipelineDef,
    run_state: &state::RunState,
    artifacts_dir: &std::path::Path,
) -> HashMap<String, HashMap<String, serde_yaml::Value>> {
    let mut by_node = HashMap::new();
    for (node_id, node_state) in &run_state.nodes {
        // A `Skipped` node counts as a settled producer: it wrote an empty artifact,
        // so it resolves to empty frontmatter.
        if !node_state.status.is_settled_complete() {
            continue;
        }
        // A pruned one never ran: a file at its iteration is an earlier lap's, which
        // its skip left alone (CORE-681), and says nothing of this pass.
        let fm = if node_state.pruned {
            HashMap::new()
        } else {
            resolve_source_frontmatter(pipeline, node_id, node_state.iter, artifacts_dir)
        };
        by_node.insert(node_id.clone(), fm);
    }
    by_node
}
