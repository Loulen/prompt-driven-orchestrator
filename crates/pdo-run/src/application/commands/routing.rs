//! `force_route`: an explicit exit from a node or region, short-circuiting its
//! `when:` edges — the lever for a Run wedged `unrouted`.

use std::collections::BTreeSet;

use super::*;
use crate::application::reopen::{append_reopen_for_route, take_back_skips};
use crate::domain::graph_resolver::downstream_subgraph_excluding;

pub(super) async fn force_route(
    state: Arc<Runs>,
    run_id: String,
    from: String,
    target: String,
) -> Response {
    // Held to the re-open: a pass writing its skips meanwhile would be read
    // halfway, and leave the target reset but what follows it skipped.
    let reset = state.begin_reset(&run_id).await;
    let (_, run_state) = match load_projected(&state, &run_id).await {
        Ok(v) => v,
        Err(resp) => return *resp,
    };
    let pipeline_path = resolve_run_pipeline_path(&state, &run_state);
    let mut skips = Vec::new();
    if let Some(pipeline) = std::fs::read_to_string(&pipeline_path)
        .ok()
        .and_then(|yaml| pipeline::parse_pipeline(&yaml).ok())
        .map(|p| p.pipeline)
    {
        let from_ok = pipeline.nodes.iter().any(|n| n.id == from)
            || pipeline.loops.iter().any(|r| r.id == from);
        if !from_ok {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({
                    "error": format!("force_route source '{from}' is neither a node nor a region in the pipeline")
                })),
            )
                .into_response();
        }
        if !pipeline.nodes.iter().any(|n| n.id == target) {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({
                    "error": format!("force_route target '{target}' is not a node in the pipeline")
                })),
            )
                .into_response();
        }
        skips = skips_in_the_way(&pipeline, &run_state, &from, &target);
    } else {
        warn!("force_route: pipeline snapshot unreadable for run {run_id}; skipping endpoint validation");
    }

    let mut cmd_event = event::Event {
        id: None,
        run_id: run_id.clone(),
        ts: pdo_kernel::clock::now_iso(),
        kind: event::EventKind::CommandIssued,
        node_id: None,
        iter: None,
        payload: Some(serde_json::json!({
            "command": "force_route",
            "from": from,
            "target": target,
        })),
    };
    take_back_skips(&state, &run_state, &skips, &mut cmd_event);
    if let Err(e) = append_event(&state, &cmd_event).await {
        return (StatusCode::INTERNAL_SERVER_ERROR, format!("error: {e}")).into_response();
    }

    let needs_reopen = matches!(
        run_state.status,
        state::RunStatus::Halted | state::RunStatus::Failed
    ) || (run_state.status == state::RunStatus::AwaitingUser
        && run_state.awaiting_reason.is_some());
    if needs_reopen {
        if let Err(e) = append_reopen_for_route(&state, &run_id).await {
            error!("failed to append resume_run after force_route: {e}");
        }
    }

    drop(reset);

    let summary = re_evaluate_after_command(&state, &run_id).await;
    info!("force_route: {from} -> {target} in run {run_id}");
    (StatusCode::OK, Json(summary.into_response_body())).into_response()
}

/// The skips a route forced from `from` to `target` takes back: `target`, when
/// its branch was not taken, and the nodes skipped after it, along the edges or
/// the routes forced earlier. A settled node is never launched. Whatever the
/// state of the Run, at work included, unless it is over: nothing is launched
/// in it then. A source that was skipped itself routes nothing: none then.
fn skips_in_the_way(
    pipeline: &pipeline::PipelineDef,
    run_state: &state::RunState,
    from: &str,
    target: &str,
) -> Vec<String> {
    let over = matches!(
        run_state.status,
        state::RunStatus::Completed | state::RunStatus::Skipped | state::RunStatus::Archived
    );
    if over || !run_state.is_pruned(target) || run_state.is_pruned(from) {
        return Vec::new();
    }
    let back_edges = loop_region::bounded_reentry_edges(pipeline);
    let mut reached: BTreeSet<String> = BTreeSet::new();
    let mut to_walk = vec![target.to_string()];
    while let Some(node_id) = to_walk.pop() {
        let after = downstream_subgraph_excluding(pipeline, &node_id, &back_edges);
        for id in std::iter::once(node_id).chain(after) {
            if !reached.contains(&id) {
                to_walk.extend(run_state.forced_routes.get(&id).cloned());
                reached.insert(id);
            }
        }
    }
    reached.retain(|id| run_state.is_pruned(id));
    reached.into_iter().collect()
}
