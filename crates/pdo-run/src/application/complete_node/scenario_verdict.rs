//! The Verdicts de passage a completion records (MT-19, amendment of
//! ADR-0081): one `scenario_verdict_recorded` per output port that declares
//! the reserved key `scenario_verdict` and carries `pass` or `fail`.

use std::path::Path;

use pdo_pipeline::adapters::frontmatter_file::parse_frontmatter_from_file;
use pdo_pipeline::domain::pipeline::{self, SCENARIO_VERDICT};
use tracing::warn;

use crate::application::events::append_event;
use crate::domain::{blackboard, event};
use crate::Runs;

/// The Verdicts de passage of `(node_id, iter)`: its output ports, in the
/// order the Pipeline declares them, that declare `scenario_verdict` and whose
/// artifact carries `pass` or `fail`. None for a port without a readable value
/// (no artifact, no frontmatter, another word), nor for an undeclared key.
pub fn scenario_verdict_events(
    pipeline_path: &Path,
    artifacts_dir: &Path,
    run_id: &str,
    node_id: &str,
    iter: i64,
) -> Vec<event::Event> {
    let Some(parsed) = std::fs::read_to_string(pipeline_path)
        .ok()
        .and_then(|yaml| pipeline::parse_pipeline(&yaml).ok())
    else {
        return Vec::new();
    };
    let Some(node) = parsed.pipeline.nodes.iter().find(|n| n.id == node_id) else {
        return Vec::new();
    };
    node.outputs
        .iter()
        .filter(|port| pipeline::declares_scenario_verdict(port))
        .filter_map(|port| {
            let path = blackboard::artifact_path(artifacts_dir, node_id, iter, &port.name);
            let fields = parse_frontmatter_from_file(&path).ok()?;
            let verdict = pipeline::scenario_verdict_of(fields.get(SCENARIO_VERDICT)?)?;
            Some(event::Event {
                id: None,
                run_id: run_id.to_string(),
                ts: pdo_kernel::clock::now_iso(),
                kind: event::EventKind::ScenarioVerdictRecorded,
                node_id: Some(node_id.to_string()),
                iter: Some(iter),
                payload: Some(serde_json::json!({
                    "node": node_id,
                    "iter": iter,
                    "port": port.name,
                    "verdict": verdict,
                })),
            })
        })
        .collect()
}

/// Appends the Verdicts de passage of `(node_id, iter)`, right after its
/// terminal completion event. Best-effort: the node is already complete, so
/// a verdict that cannot be written is logged, never a refusal.
pub async fn record_scenario_verdicts(
    state: &Runs,
    pipeline_path: &Path,
    artifacts_dir: &Path,
    run_id: &str,
    node_id: &str,
    iter: i64,
) {
    for verdict in scenario_verdict_events(pipeline_path, artifacts_dir, run_id, node_id, iter) {
        if let Err(e) = append_event(state, &verdict).await {
            warn!("scenario verdict of {node_id} iter {iter} in run {run_id} not recorded: {e}");
        }
    }
}
