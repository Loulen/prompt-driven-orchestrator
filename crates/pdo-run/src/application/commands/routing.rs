//! `force_route`: an explicit exit from a node or region, short-circuiting its
//! `when:` edges — the lever for a Run wedged `unrouted`.

use std::collections::BTreeSet;

use tokio::sync::OwnedRwLockWriteGuard;

use super::lifecycle::drive_after_reopen;
use super::*;
use crate::application::rearm_sandbox::Rearmed;
use crate::application::reopen::{append_reopen_for_route, routing_reopens, take_back_skips};
use crate::application::scheduler::stall::{reconcile_run_level_stall, StallPass};
use crate::domain::graph_resolver::downstream_subgraph_excluding;

/// Who takes back the skips of the branches not taken when a command re-opens
/// its Run.
pub(super) enum Skips {
    /// The re-open, all of them.
    Reopen,
    /// The gesture's own event did, for those it reaches: the others stay, as do
    /// the nodes `still_stopped`.
    Gesture { still_stopped: Vec<String> },
}

/// A Run a command on the routing is about to write to: its container up if the
/// command re-opens it, and nothing else advancing it until the command is
/// written. The pass that parked it may have been writing its skips: read
/// halfway, some would be taken back and what follows them left skipped.
pub(super) struct Held {
    pub events: Vec<event::Event>,
    rearmed: Rearmed,
    reopens: bool,
    reset: OwnedRwLockWriteGuard<()>,
}

impl Held {
    /// Hold `run_state`, which the command re-opens if it `reopens`. The
    /// container first: it may take minutes, which must hold back nobody.
    pub(super) async fn take(
        state: &Arc<Runs>,
        mut run_state: state::RunState,
        reopens: impl Fn(&state::RunState) -> bool,
    ) -> Result<Self, Box<Response>> {
        let run_id = run_state.run_id.clone();
        loop {
            let brought_up = reopens(&run_state);
            let mut rearmed = match rearm_if(state, run_state, brought_up).await {
                Ok(rearmed) => rearmed,
                Err(refused) => return Err(Box::new(refused.into_response())),
            };
            let reset = state.begin_reset(&run_id).await;
            let (events, now) = match load_projected(state, &run_id).await {
                Ok(loaded) => loaded,
                Err(refusal) => {
                    rearmed.settle().await;
                    return Err(refusal);
                }
            };
            let reopens_now = reopens(&now);
            if reopens_now && !brought_up {
                // Ended or parked meanwhile: its container first.
                run_state = now;
                continue;
            }
            rearmed.run_state = now;
            return Ok(Self {
                events,
                rearmed,
                reopens: reopens_now,
                reset,
            });
        }
    }

    /// The Run as it stands now.
    pub(super) fn run_state(&self) -> &state::RunState {
        &self.rearmed.run_state
    }

    /// The command is refused: nothing written, the container as it was.
    async fn give_up(self) {
        drop(self.reset);
        self.rearmed.settle().await;
    }

    /// Write `command`, then the re-open of the Run if it needs one: the event
    /// of every command on the routing. `Err`: nothing written.
    pub(super) async fn issue(
        self,
        state: &Runs,
        command: event::Event,
        skips: Skips,
    ) -> anyhow::Result<()> {
        let Self {
            rearmed,
            reopens,
            reset,
            ..
        } = self;
        if let Err(e) = append_event(state, &command).await {
            drop(reset);
            rearmed.settle().await;
            return Err(e);
        }
        if reopens {
            let ended = &rearmed.run_state;
            let reopened = match skips {
                Skips::Reopen => append_reopen(state, ended, "resume_run").await,
                Skips::Gesture { still_stopped } => {
                    append_reopen_for_route(state, &ended.run_id, &still_stopped).await
                }
            };
            if let Err(e) = reopened {
                error!(
                    "failed to append resume_run after {:?}: {e}",
                    command.payload
                );
                drop(reset);
                rearmed.settle().await;
                return Ok(());
            }
        }
        drop(reset);
        rearmed.mark_ready(state).await;
        Ok(())
    }
}

pub(super) async fn force_route(
    state: Arc<Runs>,
    run_id: String,
    from: String,
    target: String,
) -> Response {
    let (_, run_state) = match load_projected(&state, &run_id).await {
        Ok(v) => v,
        Err(resp) => return *resp,
    };
    let pipeline_path = resolve_run_pipeline_path(&state, &run_state);
    let snapshot = std::fs::read_to_string(&pipeline_path)
        .ok()
        .and_then(|yaml| pipeline::parse_pipeline(&yaml).ok())
        .map(|p| p.pipeline);
    if let Some(pipeline) = &snapshot {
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
        // Before the container of an ended Run comes up, which may take minutes.
        if let Some(refused) = too_late(pipeline, &run_state, &target) {
            return refused;
        }
    } else {
        warn!("force_route: pipeline snapshot unreadable for run {run_id}; skipping endpoint validation");
    }

    let held = match Held::take(&state, run_state, routing_reopens).await {
        Ok(held) => held,
        Err(refused) => return *refused,
    };
    // Asked again: a node may have started since.
    let refused = snapshot
        .as_ref()
        .and_then(|pipeline| too_late(pipeline, held.run_state(), &target));
    if let Some(refused) = refused {
        held.give_up().await;
        return refused;
    }
    let before = Standing::of(held.run_state());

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
    let mut still_stopped = Vec::new();
    if let Some(pipeline) = &snapshot {
        still_stopped = stopped_out_of_reach(pipeline, held.run_state(), &target);
        let skips = skips_in_the_way(pipeline, held.run_state(), &from, &target);
        take_back_skips(&state, held.run_state(), &skips, &mut cmd_event);
    }
    let reopened = held.reopens;
    let skips = Skips::Gesture { still_stopped };
    if let Err(e) = held.issue(&state, cmd_event, skips).await {
        return (StatusCode::INTERNAL_SERVER_ERROR, format!("error: {e}")).into_response();
    }

    let mut summary = re_evaluate_after_command(&state, &run_id).await;
    if reopened {
        // What the end of the Run stopped runs again: the target may wait for it.
        summary = drive_after_reopen(&state, &run_id, summary).await;
    }
    if summary.terminal.is_none() {
        // The target may wait for a node only its user starts again: the Run waits
        // for that person now, not once the periodic sweep finds it idle.
        let pass = StallPass::Routed;
        Box::pin(reconcile_run_level_stall(&state, &run_id, pass)).await;
    }
    info!("force_route: {from} -> {target} in run {run_id}");
    let says_why = summary.terminal.is_some() || !summary.spawned.is_empty();
    let (events, after) = match load_projected(&state, &run_id).await {
        Ok(loaded) => loaded,
        Err(refusal) => return *refusal,
    };
    let mut answer = summary.into_body(&before, &after);
    let awaited = match &snapshot {
        Some(pipeline) => awaited_by(&state, &events, &after, pipeline, &from),
        None => Vec::new(),
    };
    if let (false, Some(answer)) = (awaited.is_empty(), answer.as_object_mut()) {
        // The route is taken, and its target will start: not a `noop`.
        answer.remove("noop");
        if !says_why {
            let nodes: Vec<String> = awaited.iter().map(|id| format!("'{id}'")).collect();
            let why = format!("'{target}' waits for {}", nodes.join(", "));
            answer.insert("reason".into(), why.into());
        }
        answer.insert("waits_for".into(), awaited.into());
    }
    (StatusCode::OK, Json(answer)).into_response()
}

/// The `409` of a route forced to `target` once a node it leads to already ran.
fn too_late(
    pipeline: &pipeline::PipelineDef,
    run_state: &state::RunState,
    target: &str,
) -> Option<Response> {
    let ran = scheduler::already_ran_after(pipeline, run_state, target);
    if ran.is_empty() {
        return None;
    }
    let body = serde_json::json!({
        "error": "next_node_already_ran",
        "message": scheduler::too_late_reason(pipeline, run_state, target, &ran),
        "already_ran": ran,
    });
    Some((StatusCode::CONFLICT, Json(body)).into_response())
}

/// The nodes the target of the route forced from `from` waits for, on the Run as
/// the command left it. None in a Run that is over: nothing starts there.
fn awaited_by(
    state: &Runs,
    events: &[event::Event],
    run_state: &state::RunState,
    pipeline: &pipeline::PipelineDef,
    from: &str,
) -> Vec<String> {
    if run_state.status.is_terminal() {
        return Vec::new();
    }
    let vars = resolve_run_variables(pipeline, events);
    let artifacts_dir = run_artifacts_dir(state, run_state);
    let frontmatter = resolve_completed_frontmatter(pipeline, run_state, &artifacts_dir);
    scheduler::awaited_by_a_route(pipeline, run_state, from, &frontmatter, &vars)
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
    let mut reached = reached_from(pipeline, run_state, target);
    reached.retain(|id| run_state.is_pruned(id));
    reached.into_iter().collect()
}

/// The nodes a route forced to `target` in a Run that waits for its user leaves
/// stopped: those it does not lead to. Their user stopped them, and starts them
/// again. A Run that ended stopped its nodes itself: they run again.
fn stopped_out_of_reach(
    pipeline: &pipeline::PipelineDef,
    run_state: &state::RunState,
    target: &str,
) -> Vec<String> {
    if run_state.status != state::RunStatus::AwaitingUser {
        return Vec::new();
    }
    let reached = reached_from(pipeline, run_state, target);
    let nodes = run_state.nodes.values();
    let mut stopped: Vec<String> = nodes
        .filter(|n| n.status == state::NodeStatus::Stopped && !reached.contains(&n.node_id))
        .map(|n| n.node_id.clone())
        .collect();
    stopped.sort_unstable();
    stopped
}

/// `target` and what comes after it, along the edges or the routes forced earlier.
fn reached_from(
    pipeline: &pipeline::PipelineDef,
    run_state: &state::RunState,
    target: &str,
) -> BTreeSet<String> {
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
    reached
}
