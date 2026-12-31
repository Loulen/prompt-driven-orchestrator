//! The launch of a node started by hand, once [`super::start_node`] let it
//! through and its Run's container is up: its agent, its slot, its reservation,
//! its session.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use axum::extract::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use tracing::{error, info, warn};

use crate::application::admission_count::count_global_live_sessions;
use crate::application::append_event::{Appended, TransitionRejected};
use crate::application::events::{append_event, load_projected};
use crate::application::node::primitives as node_primitives;
use crate::application::node::spawn::{
    agent, launch_failed, SpawnContext, SpawnDeps, SpawnOutcome,
};
use crate::application::paths::{effective_repo_root, run_worktree};
use crate::application::rearm_sandbox::Rearmed;
use crate::application::reopen::preview_reopen;
use crate::application::scheduler::frontmatter::resolve_run_variables;
use crate::application::settings::{stored_autocomplete_turn_end, stored_session_cap};
use crate::application::start_node::{conflict, start_refusal};
use crate::domain::{admission, event, state, transition_guard};
use crate::Runs;
use pdo_pipeline::domain::pipeline::{NodeDef, PipelineDef};

/// A Start its checks let through.
pub(super) struct Start<'a> {
    pub iter: i64,
    pub node: &'a NodeDef,
    pub pipeline: &'a PipelineDef,
    pub pipeline_path: &'a Path,
    pub events: &'a [event::Event],
    /// The Run as re-opened, whether that is written yet or not.
    pub run_state: &'a state::RunState,
    pub overrides: Option<&'a HashMap<String, String>>,
    /// The audit of the command that asked.
    pub issued: Option<event::Event>,
}

/// Launch the node, or say why not: a Run left ended has its container stopped
/// again.
pub(super) async fn launch(state: &Arc<Runs>, start: Start<'_>, rearmed: Rearmed) -> Response {
    let mut rearmed = Some(rearmed);
    let answer = reserve_and_launch(state, start, &mut rearmed).await;
    // Out of the admission lock, which holds back every launch of the daemon.
    if let Some(unused) = rearmed {
        unused.settle().await;
    }
    answer
}

/// Writes each per-port inline-content override to an artifact under the node's
/// iteration dir and returns the port-keyed map `start_node` consumes. This is what
/// lets a `start_node`/`skip_node` supply a **dummy input** without the upstream
/// having produced: the resolver reads these paths in place of the edge-resolved
/// ones. A per-port write failure is skipped with a `warn!` (ADR-0001) rather than
/// failing the whole spawn.
pub fn materialize_override_inputs(
    artifacts_dir: &std::path::Path,
    node_id: &str,
    iter: i64,
    overrides: &HashMap<String, String>,
) -> HashMap<String, std::path::PathBuf> {
    let mut out = HashMap::new();
    for (port, content) in overrides {
        let dir = artifacts_dir
            .join(node_id)
            .join(format!("iter-{iter}"))
            .join("__override__")
            .join(port);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            warn!("failed to create override dir for {node_id}.{port}: {e}");
            continue;
        }
        let path = dir.join("output.md");
        match std::fs::write(&path, content) {
            Ok(()) => {
                out.insert(port.clone(), path);
            }
            Err(e) => warn!("failed to write override artifact for {node_id}.{port}: {e}"),
        }
    }
    out
}

/// The answer to a Start on a node whose session is up.
pub(super) fn already_running() -> Response {
    conflict("node is already running")
}

/// The `400` of a Start its pipeline or its agent refuses.
pub(super) fn refused(reason: String) -> Response {
    let error = Json(serde_json::json!({ "error": reason }));
    (StatusCode::BAD_REQUEST, error).into_response()
}

/// The `500` of a Start whose session could not be opened, for `reason`.
fn failed(reason: String) -> Response {
    let error = Json(serde_json::json!({ "error": reason }));
    (StatusCode::INTERNAL_SERVER_ERROR, error).into_response()
}

/// Write the start `prepared`: the re-open an ended Run needs, the audit
/// `issued`, then the `NodeStarted`. `Err`, the answer: the Run no longer takes
/// this start, and nothing is written, or the log does not hold it.
///
/// To call with the admission lock held, which holds back the end of the Run.
/// Its pause is held back here, from the last read of the log to the write: the
/// preparation, which may be long, let it through.
async fn write_start(
    state: &Runs,
    run_id: &str,
    prepared: &node_primitives::StartNodeResult,
    issued: Option<event::Event>,
    rearmed: &mut Option<Rearmed>,
) -> Result<(), Box<Response>> {
    let _pause_held_back = state.hold_pause().await;
    let (events, now) = load_projected(state, run_id).await?;
    let reopened = preview_reopen(&events, now.clone());
    for start in &prepared.events {
        if let Some(reason) = start_refusal(&reopened, start) {
            return Err(Box::new(conflict(reason)));
        }
    }
    if let Some(mut admitted) = rearmed.take() {
        // Asked of the state as projected: the preview already reads live.
        admitted.run_state = now;
        admitted.reopen(state).await.map_err(unwritten)?;
    }
    // CORE-506: en lancement from its reservation on.
    if let Some(spawn) = &prepared.spawn {
        state
            .runner()
            .expect_launch(spawn.key(), &spawn.session_name);
    }
    let issued = issued.map(|ev| event::Event {
        ts: pdo_kernel::clock::now_iso(),
        ..ev
    });
    for ev in issued.iter().chain(&prepared.events) {
        if let Appended::NoOp { reason } = append_event(state, ev).await.map_err(unwritten)? {
            return Err(Box::new(conflict(reason)));
        }
    }
    Ok(())
}

/// The answer to a Start whose events the log did not take: the refusal of the
/// transition guard (the Run archived meanwhile), or the failure of the write.
fn unwritten(error: anyhow::Error) -> Box<Response> {
    error!("a start by hand could not be written: {error:#}");
    Box::new(match error.downcast_ref::<TransitionRejected>() {
        Some(rejected) => conflict(rejected.reason.to_string()),
        None => failed(format!("error: {error:#}")),
    })
}

/// `rearmed` is taken once the re-open is written.
async fn reserve_and_launch(
    state: &Arc<Runs>,
    start: Start<'_>,
    rearmed: &mut Option<Rearmed>,
) -> Response {
    let Start {
        iter,
        node,
        pipeline,
        pipeline_path,
        events,
        run_state,
        overrides,
        issued,
    } = start;
    let (run_id, node_id) = (run_state.run_id.as_str(), node.id.as_str());
    let repo_root = effective_repo_root(state, run_state);
    let worktree_dir = run_worktree(state, run_state);
    let artifacts_dir = worktree_dir.join(".pdo").join("artifacts");
    let resolved_vars = resolve_run_variables(pipeline, events);

    // Materialize any operator-supplied per-port overrides into artifacts, so the
    // node runs on the dummy input(s) even though its upstream never produced.
    let override_paths = overrides
        .map(|ov| materialize_override_inputs(&artifacts_dir, node_id, iter, ov))
        .filter(|m| !m.is_empty());

    // The very resolution of the scheduler's spawn: a node gets the same agent,
    // model, effort and skills whoever starts it.
    let spawn_ctx = SpawnContext {
        pipeline,
        run_id,
        pipeline_path,
        worktree_dir: &worktree_dir,
        artifacts_dir: &artifacts_dir,
        resolved_vars: &resolved_vars,
        repo_root: &repo_root,
    };
    let run = Some((events, run_state));
    let resolving = agent::resolve(SpawnDeps::from_state(state), &spawn_ctx, node, run);
    let agent = match Box::pin(resolving).await {
        Ok(agent) => agent,
        Err(refusal) => return refused(refusal.reason),
    };

    use crate::application::node::extension_launch as ext;
    let kind = ext::node_kind(&node.node_type);
    let extension_contribution = ext::contribution(state, run_state, node_id, iter, kind).await;
    // CORE-382: the declared variables, read fresh for this launch.
    let declared_layers = crate::application::node::declared_env::DeclaredLayers::read(
        state,
        run_state,
        node_id,
        pipeline_path,
    )
    .await;
    let params = node_primitives::StartNodeParams {
        run_id,
        node_id,
        iter,
        overrides: override_paths,
        pipeline,
        run_state,
        artifacts_dir: &artifacts_dir,
        worktree_dir: &worktree_dir,
        repo_root: &repo_root,
        pipeline_path,
        resolved_vars: &resolved_vars,
        daemon_port: state.port,
        runner: state.runner(),
        attempt: crate::domain::attempt::next_attempt(events, node_id, iter),
        agent,
        skills: state.skills.as_ref(),
        // Read fresh, or a force-spawned node silently misses the `Stop` hook on
        // this seam alone.
        inject_hook: stored_autocomplete_turn_end(state).await,
        extension: extension_contribution,
        declared_layers,
    };

    // Hold the lock from the count until the reservation event is appended, as
    // `spawn_node` does, or concurrent force-spawns both claim the same free slot
    // and overshoot the cap toward the tmux-server collapse point.
    // No pruning pass between the re-open and the `NodeStarted`: it would skip
    // again what follows the node. Taken before the admission, as an advance is.
    let reset = state.begin_reset(run_id).await;
    let admission_guard = state.admission_lock.lock().await;
    // Another Start may have launched the node while this one resolved its agent:
    // the log is read again under the lock, as `spawn_node` does (ADR-0050 §2).
    let as_projected = match load_projected(state, run_id).await {
        Ok((_, run)) => run,
        Err(refusal) => return *refusal,
    };
    if transition_guard::started_iteration(&as_projected, node_id, iter) {
        return already_running();
    }
    let cap = crate::adapters::env::configured_cap_with(stored_session_cap(state).await);
    let live = count_global_live_sessions(state).await;
    // CORE-527: the cap bounds the daemon's machine only.
    if admission::runs_on_daemon_machine(run_state) && !admission::can_admit(live, cap) {
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": "session cap reached",
                "live_sessions": live,
                "cap": cap,
            })),
        )
            .into_response();
    }

    let result = node_primitives::start_node(&params);
    if result.outcome == node_primitives::PrimitiveOutcome::Executed {
        if let Err(answer) = write_start(state, run_id, &result, issued, rearmed).await {
            // No session without its `NodeStarted`: what was made for it goes.
            let made = result.spawn.as_ref().and_then(|s| s.created.as_ref());
            if let Some((dir, branch)) = made {
                state
                    .runner()
                    .reap_orphan_sub_worktree(&repo_root, dir, branch);
            }
            return *answer;
        }
    }

    drop(reset);
    // Reserved: the launch may wait minutes for its Runner, and every other
    // launch of the daemon waits for this lock.
    drop(admission_guard);

    // Reserve, THEN spawn (ADR-0038). Spawning first leaves a live session with no
    // `NodeStarted` in the log, and the orphan sweep kills exactly that. A start
    // the log does not hold returned above; a spawn that fails from here on is
    // recorded and answered as `spawn_node`'s is.
    if let Some(spawn) = &result.spawn {
        match spawn.execute(state.runner()) {
            // CORE-61: the session is up, started by the Run's creator. The
            // `NodeLaunched` reply is applied as it arrives: acknowledged.
            Ok(launched) => {
                state.runner_link().settled(&launched);
                // CORE-506: answered once its node moved on, it is stopped.
                let stopped = crate::application::node::late_launch::stop_if_moved_on(
                    state,
                    spawn.key(),
                    &spawn.session_name,
                )
                .await;
                if !stopped {
                    state
                        .sessions()
                        .started_named(&spawn.session_name, run_state.created_by.clone());
                    // CORE-400: its harness may block on a dialog.
                    if let Some(agent) = &params.agent {
                        state.dialog_watch().watch(
                            spawn.key().clone(),
                            &spawn.session_name,
                            agent.harness(),
                        );
                    }
                }
            }
            Err(e) => {
                let deps = SpawnDeps::from_state(state);
                let made = spawn.created.as_ref();
                return match launch_failed(deps, &spawn.command, made, e).await {
                    SpawnOutcome::Failed { reason } => failed(reason),
                    // Its session is up already: another launch won.
                    _ => already_running(),
                };
            }
        }
    }

    match result.outcome {
        node_primitives::PrimitiveOutcome::Executed => {
            info!("force_spawn_node: started {node_id} iter {iter} in run {run_id}");
            (
                StatusCode::OK,
                Json(serde_json::json!({ "ok": true, "iter": iter })),
            )
                .into_response()
        }
        node_primitives::PrimitiveOutcome::AlreadyDone => (
            StatusCode::OK,
            Json(serde_json::json!({ "ok": true, "already_running": true })),
        )
            .into_response(),
        node_primitives::PrimitiveOutcome::Rejected { reason } => refused(reason),
    }
}
