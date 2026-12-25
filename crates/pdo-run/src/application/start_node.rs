//! `StartNode`: force-spawn a node out of dependency order — the canvas's
//! Start button and the Manager's `start_node` share [`force_spawn_node`].

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use tracing::{error, info, warn};

use crate::application::admission_count::count_global_live_sessions;
use crate::application::events::{append_event, load_projected};
use crate::application::gesture;
use crate::application::node::primitives as node_primitives;
use crate::application::node::spawn::{agent, SpawnContext, SpawnDeps};
use crate::application::operations::on_node;
use crate::application::paths::effective_repo_root;
use crate::application::paths::resolve_pipeline_path;
use crate::application::paths::run_scoped_pipeline_path;
use crate::application::reopen::{embed_reopen_for_targeted_command, preview_reopen};
use crate::application::scheduler::frontmatter::resolve_run_variables;
use crate::application::settings::stored_autocomplete_turn_end;
use crate::application::settings::stored_session_cap;
use crate::domain::{admission, transition_guard};
use crate::domain::{event, state};
use crate::Runs;
use pdo_kernel::Actor;
use pdo_pipeline::domain::pipeline;

/// `StartNode`: the operator force-spawns a node out of dependency order (the
/// canvas's Start button).
#[derive(Debug, Clone)]
pub struct StartNode {
    pub run_id: String,
    pub node_id: String,
}

impl Runs {
    /// REST entry point for the UI **Start** button: force-spawn `node_id` out of
    /// dependency order. A thin wrapper — the logic and guards live in the shared
    /// [`force_spawn_node`], which the `start_node` `/commands` kind also calls, so the
    /// two consumers cannot drift.
    pub async fn start_node(self: &Arc<Self>, actor: &Actor, command: StartNode) -> Response {
        let run_id = command.run_id.clone();
        gesture::by(actor, &run_id, self.start_node_gesture(actor, command)).await
    }

    async fn start_node_gesture(self: &Arc<Self>, actor: &Actor, command: StartNode) -> Response {
        let StartNode { run_id, node_id } = command;
        if let Err(denied) = self
            .authorize(actor, &on_node("start", &run_id, &node_id))
            .await
        {
            return denied.into_response();
        }
        let state = self;

        force_spawn_node(state, &run_id, &node_id, None, None).await
    }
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

/// The `409` of a Start the Run refuses as it stands.
fn conflict(reason: impl Into<String>) -> Response {
    let error = Json(serde_json::json!({ "error": reason.into() }));
    (StatusCode::CONFLICT, error).into_response()
}

/// The answer to a Start on a node whose session is up.
fn already_running() -> Response {
    conflict("node is already running")
}

/// Force-spawn a node now, without waiting for its upstream producers. The single
/// implementation behind both consumers: the UI **Start** button and the Pipeline
/// Manager `start_node` `/commands` kind, so the guards live in exactly one place.
///
/// Guards run **before** any side effect, in order:
///  - run must exist (`404`) and the node must not already be `Running` (`409`);
///  - the derived `NodeStarted` is pre-validated through [`transition_guard`], which
///    is what makes the refusal a `409` here instead of an `error!` swallowed by the
///    append loop below. `RunStatus::is_live()` is deliberately *not* the predicate:
///    it admits `Paused`, which the append backstop rejects, and that gap would
///    orphan a session on a paused run. Pre-validating the actual event with the same
///    guard the backstop uses keeps the two in lockstep.
///  - `admission_lock` is held across the spawn + append so the cap check is an
///    atomic check-and-reserve, as `spawn_node` does. Force-spawn fails fast rather
///    than queueing to `waiting` — "start now" must not silently defer.
///
/// `issued`, the audit of the command that asked, is written right before the
/// `NodeStarted`, after the re-open of an ended Run (ADR-0049): a refused start
/// writes no event (ADR-0037 §3).
pub async fn force_spawn_node(
    state: &Arc<Runs>,
    run_id: &str,
    node_id: &str,
    overrides: Option<&HashMap<String, String>>,
    issued: Option<event::Event>,
) -> Response {
    let (events, run_state) = match load_projected(state, run_id).await {
        Ok(loaded) => loaded,
        Err(refusal) => return *refusal,
    };

    if let Some(refusal) = crate::application::node_known::unknown_node(state, &run_state, node_id)
    {
        return refusal;
    }

    // A Start on a terminal (or incident-parked) Run re-opens it (ADR-0049). The
    // guards below read the Run as re-opened; the re-open itself is written once
    // the start is admitted, so a refusal leaves an ended Run ended.
    let run_state = preview_reopen(&events, run_state);

    if let Some(ns) = run_state.nodes.get(node_id) {
        if ns.status == state::NodeStatus::Running {
            return already_running();
        }
    }

    let iter = run_state
        .nodes
        .get(node_id)
        .map(state::NodeState::next_start_iter)
        .unwrap_or(1);

    // This path drives `node_primitives::start_node`, not `spawn_node`, so it needs
    // the sandbox precondition stated AGAIN — the same `docker exec` on a container
    // that does not exist yet would die the same way. 409 rather than a silent defer:
    // "start now" must not queue.
    if let Some(reason) = run_state.sandbox_spawn_block() {
        return conflict(reason);
    }

    // Pre-validate against the SAME transition guard that backstops `append_event`,
    // BEFORE any tmux session exists, so a refused start leaves no orphan session.
    let started_probe = event::Event {
        id: None,
        run_id: run_id.to_string(),
        ts: pdo_kernel::clock::now_iso(),
        kind: event::EventKind::NodeStarted,
        node_id: Some(node_id.to_string()),
        iter: Some(iter),
        payload: None,
    };
    match transition_guard::validate_transition(Some(&run_state), &started_probe) {
        transition_guard::Verdict::Allow => {}
        transition_guard::Verdict::NoOp { reason } => return conflict(reason),
        transition_guard::Verdict::Reject { reason } => return conflict(reason.to_string()),
    }

    let repo_root = effective_repo_root(state, &run_state);
    let pipeline_path = {
        let run_scoped =
            run_scoped_pipeline_path(&crate::application::paths::run_dir(state, &run_state));
        if run_scoped.exists() {
            run_scoped
        } else {
            resolve_pipeline_path(&repo_root, &run_state.pipeline_name)
        }
    };
    let Ok(yaml) = std::fs::read_to_string(&pipeline_path) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": "cannot read pipeline" })),
        )
            .into_response();
    };
    let Ok(parse_result) = pipeline::parse_pipeline(&yaml) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": "cannot parse pipeline" })),
        )
            .into_response();
    };
    let pipeline_def = parse_result.pipeline;
    let refused = |reason: String| {
        let error = Json(serde_json::json!({ "error": reason }));
        (StatusCode::BAD_REQUEST, error).into_response()
    };
    let Some(node) = pipeline_def.nodes.iter().find(|n| n.id == node_id) else {
        return refused(format!("node '{node_id}' not found in pipeline"));
    };

    let worktree_dir = crate::application::paths::run_worktree(state, &run_state);
    let artifacts_dir = worktree_dir.join(".pdo").join("artifacts");
    let resolved_vars = resolve_run_variables(&pipeline_def, &events);

    // Materialize any operator-supplied per-port overrides into artifacts, so the
    // node runs on the dummy input(s) even though its upstream never produced.
    let override_paths = overrides
        .map(|ov| materialize_override_inputs(&artifacts_dir, node_id, iter, ov))
        .filter(|m| !m.is_empty());

    // The very resolution of the scheduler's spawn: a node gets the same agent,
    // model, effort and skills whoever starts it.
    let spawn_ctx = SpawnContext {
        pipeline: &pipeline_def,
        run_id,
        pipeline_path: &pipeline_path,
        worktree_dir: &worktree_dir,
        artifacts_dir: &artifacts_dir,
        resolved_vars: &resolved_vars,
        repo_root: &repo_root,
    };
    let run = Some((events.as_slice(), &run_state));
    let resolving = agent::resolve(SpawnDeps::from_state(state), &spawn_ctx, node, run);
    let agent = match Box::pin(resolving).await {
        Ok(agent) => agent,
        Err(refusal) => return refused(refusal.reason),
    };

    use crate::application::node::extension_launch as ext;
    let kind = ext::node_kind(&node.node_type);
    let extension_contribution = ext::contribution(state, &run_state, node_id, iter, kind).await;
    // CORE-382: the declared variables, read fresh for this launch.
    let declared_layers = crate::application::node::declared_env::DeclaredLayers::read(
        state,
        &run_state,
        node_id,
        &pipeline_path,
    )
    .await;
    let params = node_primitives::StartNodeParams {
        run_id,
        node_id,
        iter,
        overrides: override_paths,
        pipeline: &pipeline_def,
        run_state: &run_state,
        artifacts_dir: &artifacts_dir,
        worktree_dir: &worktree_dir,
        repo_root: &repo_root,
        pipeline_path: &pipeline_path,
        resolved_vars: &resolved_vars,
        daemon_port: state.port,
        runner: state.runner(),
        attempt: crate::domain::attempt::next_attempt(&events, node_id, iter),
        agent,
        skills: state.skills.as_ref(),
        // Read fresh, or a force-spawned node silently misses the `Stop` hook on
        // this seam alone.
        inject_hook: stored_autocomplete_turn_end(state).await,
        extension: extension_contribution,
        declared_layers,
    };

    // Hold the lock from the count until the reservation event is appended — exactly
    // as `spawn_node` does — or concurrent force-spawns both claim the same free slot
    // and overshoot the cap toward the tmux-server collapse point.
    // No pruning pass between the re-open and the `NodeStarted`: it would skip
    // again what follows the node. Taken before the admission, as an advance is.
    let reset = state.begin_reset(run_id).await;
    let _admission_guard = state.admission_lock.lock().await;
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
    if admission::runs_on_daemon_machine(&run_state) && !admission::can_admit(live, cap) {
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
    let executed = result.outcome == node_primitives::PrimitiveOutcome::Executed;
    if executed {
        // Asked of the state as projected: the preview already reads live.
        if let Err(e) = embed_reopen_for_targeted_command(state, run_id, as_projected).await {
            return (StatusCode::INTERNAL_SERVER_ERROR, format!("error: {e}")).into_response();
        }
    }
    let issued = issued.map(|ev| event::Event {
        ts: pdo_kernel::clock::now_iso(),
        ..ev
    });

    // CORE-506: en lancement from its reservation on.
    if let Some(spawn) = &result.spawn {
        state
            .runner()
            .expect_launch(spawn.key(), &spawn.session_name);
    }
    for ev in issued.iter().filter(|_| executed).chain(&result.events) {
        if let Err(e) = append_event(state, ev).await {
            error!("failed to append event: {e}");
        }
    }

    drop(reset);

    // Reserve, THEN spawn (ADR-0038). Spawning first leaves a live session with no
    // `NodeStarted` in the log, and the orphan sweep kills exactly that. Appending
    // first also means a rejected append leaves no orphan session; the residual risk
    // (append landed, spawn failed) is what `spawn_node` has always carried.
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
                    // CORE-400: its harness may block on a dialog at start.
                    if let Some(agent) = &params.agent {
                        state.dialog_watch().watch(
                            spawn.key().clone(),
                            &spawn.session_name,
                            agent.harness(),
                        );
                    }
                }
            }
            Err(e) => error!("failed to spawn tmux session: {e}"),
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
