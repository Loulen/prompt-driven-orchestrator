//! `StartNode`: force-spawn a node out of dependency order — the canvas's
//! Start button and the Manager's `start_node` share [`force_spawn_node`], the
//! checks. The launch of a node they let through is [`super::start_launch`].

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

use crate::application::events::load_projected;
use crate::application::gesture;
use crate::application::operations::on_node;
use crate::application::paths::effective_repo_root;
use crate::application::paths::resolve_pipeline_path;
use crate::application::paths::run_scoped_pipeline_path;
use crate::application::rearm_sandbox::rearm_to_reopen;
use crate::application::reopen::preview_reopen;
use crate::application::start_launch::{self, already_running, refused, Start};
use crate::domain::transition_guard;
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

/// The `409` of a Start the Run refuses as it stands.
pub(super) fn conflict(reason: impl Into<String>) -> Response {
    let error = Json(serde_json::json!({ "error": reason.into() }));
    (StatusCode::CONFLICT, error).into_response()
}

/// Why the transition guard refuses `started`, a `NodeStarted`, in `run`.
pub(super) fn start_refusal(run: &state::RunState, started: &event::Event) -> Option<String> {
    match transition_guard::validate_transition(Some(run), started) {
        transition_guard::Verdict::Allow => None,
        transition_guard::Verdict::NoOp { reason } => Some(reason),
        transition_guard::Verdict::Reject { reason } => Some(reason.to_string()),
    }
}

/// Force-spawn a node now, without waiting for its upstream producers. The single
/// implementation behind both consumers: the UI **Start** button and the Pipeline
/// Manager `start_node` `/commands` kind, so the guards live in exactly one place.
///
/// Guards run **before** any side effect, in order:
///  - run must exist (`404`) and the node must not already be `Running` (`409`);
///  - the derived `NodeStarted` is pre-validated through [`transition_guard`], which
///    is what makes the refusal a `409` before anything is prepared. The launch asks
///    it again right before it writes, for a Pause come meanwhile.
///    `RunStatus::is_live()` is deliberately *not* the predicate: it admits
///    `Paused`, which the append backstop rejects. Pre-validating the actual event
///    with the same guard the backstop uses keeps the two in lockstep.
///  - `admission_lock` is held from the cap check to the append of the
///    `NodeStarted`, an atomic check-and-reserve, and let go before the launch, as
///    `spawn_node` does. Force-spawn fails fast rather than queueing to `waiting`
///    — "start now" must not silently defer.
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
    let as_projected = run_state.clone();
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
    if let Some(reason) = start_refusal(&run_state, &started_probe) {
        return conflict(reason);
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
    let Some(node) = pipeline_def.nodes.iter().find(|n| n.id == node_id) else {
        return refused(format!("node '{node_id}' not found in pipeline"));
    };

    // Every check of the log and of the pipeline passed: the container of an
    // ended Run is brought up before the first write, and before the agent is
    // resolved, which looks for its harness in it.
    let rearmed = match rearm_to_reopen(state, as_projected).await {
        Ok(rearmed) => rearmed,
        Err(refusal) => return refusal.into_response(),
    };
    let start = Start {
        iter,
        node,
        pipeline: &pipeline_def,
        pipeline_path: &pipeline_path,
        events: &events,
        run_state: &run_state,
        overrides,
        issued,
    };
    // Boxed: a launch is a large future, and a debug build's stack is small.
    Box::pin(start_launch::launch(state, start, rearmed)).await
}
