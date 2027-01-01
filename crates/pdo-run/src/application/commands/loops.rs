//! The commands on a loop: extend a legacy `loop` node's cycle, bump or end a
//! region, set a bounded region's cap in flight.

use super::closed_loop::{answer_closed, is_closed};
use super::reeval::re_evaluate_after_routing;
use super::routing::{Held, Skips};
use super::*;
use crate::application::reopen::routing_reopens;

/// Does an extended cycle re-open this Run? One its routing parked re-opens
/// too: the extension may route it on, and a parked Run never ends by itself.
fn extension_reopens(run_state: &state::RunState) -> bool {
    matches!(
        run_state.status,
        state::RunStatus::Halted | state::RunStatus::Failed
    ) || run_state.is_parked_by_routing()
}

/// Does a new cap on `region_id` re-open this Run? As any command on the routing,
/// unless the Run waits because a node of that loop failed or was stopped: the cap
/// changes nothing to it. The Run keeps its reason, and the node its Retry.
fn cap_reopens(
    pipeline: Option<&pipeline::PipelineDef>,
    run_state: &state::RunState,
    region_id: &str,
) -> bool {
    use state::NodeStatus::{Failed, Stale, Stopped};
    let region = pipeline.and_then(|p| p.loops.iter().find(|r| r.id == region_id));
    let undone = region.is_some_and(|region| {
        let mut members = region.members.iter();
        members.any(|id| matches!(run_state.node_status(id), Some(Failed | Stale | Stopped)))
    });
    let waits_for_it = undone
        && run_state.status == state::RunStatus::AwaitingUser
        && !run_state.is_parked_by_routing();
    routing_reopens(run_state) && !waits_for_it && !is_closed(pipeline, run_state, region_id)
}

pub(super) async fn extend_cycle(
    state: Arc<Runs>,
    run_id: String,
    node_id: String,
    additional_iter: i64,
) -> Response {
    // Validate against the run's pipeline SNAPSHOT before any event is
    // appended: a rejected command must leave no trace in the log, and a
    // library edit after launch must not affect an in-flight run.
    let (_, run_state) = match load_projected(&state, &run_id).await {
        Ok(v) => v,
        Err(resp) => return *resp,
    };
    let pipeline_path = resolve_run_pipeline_path(&state, &run_state);
    if let Some(pipeline) = std::fs::read_to_string(&pipeline_path)
        .ok()
        .and_then(|yaml| pipeline::parse_pipeline(&yaml).ok())
        .map(|p| p.pipeline)
    {
        if !pipeline.nodes.iter().any(|n| n.id == node_id) {
            return crate::application::node_known::node_not_found(&node_id);
        }
        if let Some(region) = loop_region::bounded_region_for_member(&pipeline, &node_id) {
            return (
                StatusCode::CONFLICT,
                Json(serde_json::json!({
                    "error": format!(
                        "node '{node_id}' is a member of loop region '{}'; \
                         use bump_region with region_id '{}'",
                        region.id, region.id
                    )
                })),
            )
                .into_response();
        }
    } else {
        // An unreadable snapshot can't be validated against; stay permissive
        // rather than reject blind.
        warn!("extend_cycle: pipeline snapshot unreadable for run {run_id}; skipping target validation");
    }

    let held = match Held::take(&state, run_state, extension_reopens).await {
        Ok(held) => held,
        Err(refused) => return *refused,
    };
    let before = Standing::of(held.run_state());
    let reopened = held.reopens();

    let cmd_event = event::Event {
        id: None,
        run_id: run_id.clone(),
        ts: pdo_kernel::clock::now_iso(),
        kind: event::EventKind::CommandIssued,
        node_id: Some(node_id.clone()),
        iter: None,
        payload: Some(serde_json::json!({
            "command": "extend_cycle",
            "node_id": node_id,
            "additional_iter": additional_iter,
        })),
    };
    if let Err(e) = held.issue(&state, cmd_event, Skips::Reopen).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("error: {e}") })),
        )
            .into_response();
    }

    let summary = re_evaluate_after_routing(&state, &run_id, reopened).await;

    info!("extend_cycle: node {node_id} +{additional_iter} in run {run_id}");
    summary.answer(&state, &run_id, &before).await
}

pub(super) async fn region(
    state: Arc<Runs>,
    run_id: String,
    region_id: String,
    action: RegionAction,
    kind_str: &'static str,
) -> Response {
    let mut payload = match &action {
        RegionAction::Bump { additional_iter } => serde_json::json!({
            "command": "bump_region",
            "region_id": region_id,
            "additional_iter": additional_iter,
        }),
        RegionAction::End => serde_json::json!({
            "command": "end_region",
            "region_id": region_id,
        }),
    };

    // Validate against the run's pipeline SNAPSHOT before any event is
    // appended: an unknown region_id must leave no trace in the log.
    let (_, run_state) = match load_projected(&state, &run_id).await {
        Ok(v) => v,
        Err(resp) => return *resp,
    };
    let pipeline_path = resolve_run_pipeline_path(&state, &run_state);
    let snapshot = std::fs::read_to_string(&pipeline_path)
        .ok()
        .and_then(|yaml| pipeline::parse_pipeline(&yaml).ok())
        .map(|p| p.pipeline);
    let mut bumped = None;
    if let Some(pipeline) = &snapshot {
        let Some(region) = pipeline.loops.iter().find(|r| r.id == region_id) else {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({
                    "error": format!("region '{region_id}' not found in pipeline")
                })),
            )
                .into_response();
        };
        if let RegionAction::Bump { additional_iter } = &action {
            if region.kind == pipeline::LoopKind::Bounded {
                bumped = Some((pipeline, region, *additional_iter));
            }
        }
    } else {
        warn!(
            "{kind_str}: pipeline snapshot unreadable for run {run_id}; skipping region validation"
        );
    }

    // An exhausted-unrouted region parks the run, so it is lifted back to
    // `Running` before re-evaluating. An interactive `AwaitingUser` (no
    // incident reason) is left alone: routing a region never overrides a
    // node's genuine user wait.
    let reopens = |run: &state::RunState| match &action {
        RegionAction::Bump { .. } => cap_reopens(snapshot.as_ref(), run, &region_id),
        RegionAction::End => routing_reopens(run),
    };
    let held = match Held::take(&state, run_state, reopens).await {
        Ok(held) => held,
        Err(refused) => return *refused,
    };
    if let Some((pipeline, region, laps)) = bumped {
        let cap = cap_in_force(pipeline, held.run_state(), &held.events, region);
        payload["max_iter"] = cap.saturating_add(laps).into();
    }
    let before = Standing::of(held.run_state());
    let reopened = held.reopens();
    let closed = bumped
        .map(|(pipeline, ..)| pipeline)
        .filter(|p| is_closed(Some(p), held.run_state(), &region_id));

    let cmd_event = event::Event {
        id: None,
        run_id: run_id.clone(),
        ts: pdo_kernel::clock::now_iso(),
        kind: event::EventKind::CommandIssued,
        node_id: None,
        iter: None,
        payload: Some(payload),
    };
    if let Err(e) = held.issue(&state, cmd_event, Skips::Reopen).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("error: {e}") })),
        )
            .into_response();
    }

    info!("{kind_str}: region {region_id} in run {run_id}");
    if let Some(pipeline) = closed {
        return answer_closed(&state, &run_id, pipeline, &region_id, &before).await;
    }
    let summary = re_evaluate_after_routing(&state, &run_id, reopened).await;
    summary.answer(&state, &run_id, &before).await
}

/// The laps `region` may run now, which a `bump_region` adds to: its cap, or the lap
/// it is at when the cap was lowered under it. The total goes on the log, so it holds
/// for a number and a `$var` alike, and for every lap to come. A bump older than that
/// total raised a `$var` cap only: it is counted here, until one records it.
fn cap_in_force(
    pipeline: &pipeline::PipelineDef,
    run_state: &state::RunState,
    events: &[event::Event],
    region: &pipeline::LoopRegion,
) -> i64 {
    let vars = resolve_run_variables(pipeline, events);
    let lap = run_state.loop_states.get(&region.id);
    let lap = lap.map_or(1, |ls| ls.current_iter);
    let cap = scheduler::effective_region_max_iter(run_state, region, &vars).max(lap);
    let declared_by_variable = matches!(region.max_iter, Some(serde_yaml::Value::String(_)));
    if !declared_by_variable || run_state.region_max_iter_overrides.contains_key(&region.id) {
        return cap;
    }
    let bumped = projection::collect_region_routes(events)
        .get(&region.id)
        .map_or(0, |route| route.bumped_by);
    cap.saturating_add(bumped)
}

pub(super) async fn set_region_max_iter(
    state: Arc<Runs>,
    run_id: String,
    region_id: String,
    max_iter: i64,
) -> Response {
    let payload = serde_json::json!({
        "command": "set_region_max_iter",
        "region_id": region_id,
        "max_iter": max_iter,
    });
    let response = Box::pin(set_region_cap(
        &state,
        &run_id,
        &region_id,
        payload,
        CapKind::Laps,
    ))
    .await;
    if response.status().is_success() {
        info!("set_region_max_iter: region {region_id} -> {max_iter} in run {run_id}");
    }
    response
}

/// Edit a bounded region's Plafond de coût in flight (ADR draft
/// plafond-de-cout-de-boucle). Same shape as `set_region_max_iter`, and a
/// `collection` is refused too, since it is never capped: raising the cap of a
/// Run parked « budget reached » starts the next lap now, and a cap still under
/// the spend re-parks it truthfully.
pub(super) async fn set_region_max_cost(
    state: Arc<Runs>,
    run_id: String,
    region_id: String,
    max_cost_usd: Option<f64>,
) -> Response {
    let payload = serde_json::json!({
        "command": "set_region_max_cost",
        "region_id": region_id,
        "max_cost_usd": max_cost_usd,
    });
    let response = Box::pin(set_region_cap(
        &state,
        &run_id,
        &region_id,
        payload,
        CapKind::Cost,
    ))
    .await;
    if response.status().is_success() {
        match max_cost_usd {
            Some(usd) => info!("set_region_max_cost: region {region_id} -> ${usd} in run {run_id}"),
            None => info!("set_region_max_cost: region {region_id} uncapped in run {run_id}"),
        }
    }
    response
}

/// Which cap a region command sets.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CapKind {
    /// `set_region_max_iter`.
    Laps,
    /// `set_region_max_cost`: a `collection` is never capped, so refused.
    Cost,
}

/// The shared tail of the two cap commands, boxed by both: its future is
/// large, and `dispatch` reserves room for every arm's future on the stack.
/// Validate the region against the Run's pipeline SNAPSHOT (an unknown
/// region, or a `collection` for a cost cap, answers 400 and leaves no trace),
/// append the `CommandIssued`, lift a parked Run so the new cap re-drives the
/// region now, then re-evaluate. An interactive `AwaitingUser` is left alone.
pub(super) async fn set_region_cap(
    state: &Arc<Runs>,
    run_id: &str,
    region_id: &str,
    payload: serde_json::Value,
    cap: CapKind,
) -> Response {
    let kind = match cap {
        CapKind::Laps => "set_region_max_iter",
        CapKind::Cost => "set_region_max_cost",
    };
    let (_, run_state) = match load_projected(state, run_id).await {
        Ok(v) => v,
        Err(resp) => return *resp,
    };
    let pipeline_path = resolve_run_pipeline_path(state, &run_state);
    let snapshot = std::fs::read_to_string(&pipeline_path)
        .ok()
        .and_then(|yaml| pipeline::parse_pipeline(&yaml).ok())
        .map(|p| p.pipeline);
    if let Some(pipeline) = &snapshot {
        let refusal = match pipeline.loops.iter().find(|r| r.id == region_id) {
            None => Some(format!("region '{region_id}' not found in pipeline")),
            Some(region)
                if cap == CapKind::Cost
                    && region.kind != pdo_pipeline::domain::pipeline::LoopKind::Bounded =>
            {
                Some(format!(
                    "region '{region_id}' is a collection: cost caps apply to bounded loops only"
                ))
            }
            Some(_) => None,
        };
        if let Some(error) = refusal {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": error })),
            )
                .into_response();
        }
    } else {
        warn!("{kind}: pipeline snapshot unreadable for run {run_id}; skipping region validation");
    }

    let reopens = |run: &state::RunState| cap_reopens(snapshot.as_ref(), run, region_id);
    let held = match Held::take(state, run_state, reopens).await {
        Ok(held) => held,
        Err(refused) => return *refused,
    };
    let before = Standing::of(held.run_state());
    let reopened = held.reopens();
    let closed = snapshot
        .as_ref()
        .filter(|p| is_closed(Some(p), held.run_state(), region_id));

    let cmd_event = event::Event {
        id: None,
        run_id: run_id.to_string(),
        ts: pdo_kernel::clock::now_iso(),
        kind: event::EventKind::CommandIssued,
        node_id: None,
        iter: None,
        payload: Some(payload),
    };
    if let Err(e) = held.issue(state, cmd_event, Skips::Reopen).await {
        return (StatusCode::INTERNAL_SERVER_ERROR, format!("error: {e}")).into_response();
    }

    if let Some(pipeline) = closed {
        return answer_closed(state, run_id, pipeline, region_id, &before).await;
    }
    let summary = re_evaluate_after_routing(state, run_id, reopened).await;
    summary.answer(state, run_id, &before).await
}
