//! The Run's Pipeline Manager on demand: start it from the Manager tab (the
//! `manager_enabled` setting gates only the automatic spawn at creation), stop
//! it for cost control. Both are gestures of an actor: they ask the
//! Autorisation d'opération (`run` × `start_manager` / `stop_manager`).

mod spawn;

use std::sync::Arc;

use axum::extract::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use pdo_kernel::Actor;
use serde::Serialize;
use tracing::info;
use ts_rs::TS;

pub use spawn::{apply_manager_profile_pin, spawn_manager_session};

use crate::application::events::{emit_run_event, load_projected};
use crate::application::gesture;
use crate::application::node::prompt::RunNameHint;
use crate::application::operations::on_run;
use crate::application::rearm_sandbox::{place_again, put_down_unused, rearm_sandbox, Refusal};
use crate::domain::event::EventKind;
use crate::domain::state::RunState;
use crate::Runs;

/// Response of `POST /runs/{run_id}/manager/start` (manager on demand).
#[derive(Serialize, TS)]
#[ts(export)]
pub struct ManagerStartResponse {
    pub ok: bool,
    pub session: String,
    /// `true` when THIS call spawned the session; `false` when it already
    /// existed — a double-click Start is an idempotent re-answer, not an error.
    pub created: bool,
}

impl Runs {
    /// Start the Run's Pipeline Manager on demand (manager on demand).
    ///
    /// The Manager tab's Start button is ALWAYS available — the `manager_enabled`
    /// setting gates only the automatic spawn at Run creation, never this — so the
    /// handler is gated on nothing but the Run existing, its worktree still being
    /// on disk (an archived Run has none left to work in) and, for a sandboxed
    /// Run, its container coming up.
    ///
    /// Idempotency and the racing discipline are the run shell's
    /// create-then-verify rule: `session_exists` first (a benign re-answer), spawn,
    /// then verify again — a concurrent start may have won the `new-session`, and a
    /// spawn failure after our own reservation event must read as an error, not a
    /// silent success (the projection ignores `ManagerStarted`; the wire's
    /// `has_manager` stays the observed tmux fact).
    pub async fn start_manager(self: &Arc<Self>, actor: &Actor, run_id: &str) -> Response {
        gesture::by(actor, run_id, self.start_manager_gesture(actor, run_id)).await
    }

    async fn start_manager_gesture(self: &Arc<Self>, actor: &Actor, run_id: &str) -> Response {
        if let Err(denied) = self
            .authorize(actor, &on_run("start_manager", run_id))
            .await
        {
            return denied.into_response();
        }
        let state = self;
        let (_, run_state) = match load_projected(state, run_id).await {
            Ok(t) => t,
            Err(resp) => return *resp,
        };
        match ensure_run_manager(state, run_id, &run_state, actor, None).await {
            Ok(created) => (
                StatusCode::OK,
                Json(ManagerStartResponse {
                    ok: true,
                    session: pdo_session::domain::names::manager_session_name(run_id),
                    created,
                }),
            )
                .into_response(),
            Err((status, body)) => (status, Json(body)).into_response(),
        }
    }

    /// Stop the Run's Pipeline Manager (manager on demand). Cost control is the
    /// point of the feature, so the session must be killable from the panel — not
    /// only by the orphan sweep or a manual `tmux kill-session`.
    ///
    /// Stop on a session that is already gone is a calm no-op that still answers
    /// `200` ("nothing to stop"), and still writes its `ManagerStopped` event: the
    /// projection ignores the kind, so the durable record never lies about state.
    /// On an ended Run in a sandbox, its container stops with it, unless the Run's
    /// shell is open in it.
    pub async fn stop_manager(self: &Arc<Self>, actor: &Actor, run_id: &str) -> Response {
        gesture::by(actor, run_id, self.stop_manager_gesture(actor, run_id)).await
    }

    async fn stop_manager_gesture(self: &Arc<Self>, actor: &Actor, run_id: &str) -> Response {
        if let Err(denied) = self.authorize(actor, &on_run("stop_manager", run_id)).await {
            return denied.into_response();
        }
        let state = self;
        // Durable first, kill after — the same order the start path keeps.
        emit_run_event(state, run_id, EventKind::ManagerStopped, None).await;

        let session_name = pdo_session::domain::names::manager_session_name(run_id);
        let runner = state.runner();
        let stopped = runner.session_alive(&session_name);
        if stopped {
            runner.kill_session(&session_name);
            info!("Stopped manager session: {session_name}");
        }
        // Start manager may have brought the container of an ended Run up for it.
        put_down_unused(state, run_id).await;
        (
            StatusCode::OK,
            Json(serde_json::json!({ "ok": true, "stopped": stopped })),
        )
            .into_response()
    }
}

/// The create path's name_hint discipline, reconstructed from the projected
/// state (see `projected_name_hint`): a placeholder name derives from the
/// input when there is one, a named Run is left alone.
pub(crate) fn name_hint_of(run_state: &RunState) -> RunNameHint {
    crate::application::create_run::naming::projected_name_hint(
        run_state.name.as_deref(),
        run_state.input.as_deref(),
    )
}

/// Make sure the Run's Pipeline Manager session is up, spawning it on demand
/// (manager on demand; #750 reuses it for "send to manager"), started by
/// `actor`, whose gesture asks for it (CORE-61). A manager this call spawns
/// gets `first_message` at the end of its launch prompt (CORE-239); one already
/// running does not, its caller hands the message over. `Ok(true)` when
/// THIS call spawned it, `Ok(false)` when it already existed or another start
/// won meanwhile (CORE-703); `Err` carries the status + JSON body the HTTP
/// surfaces answer with (`409` no worktree, `500` the session did not come up).
///
/// The Manager of a sandboxed Run runs in its container, which the end of the
/// Run stopped: it is brought up first, or the start is refused with the reason
/// and nothing written. The Run is not re-opened.
///
/// Idempotency and the racing discipline are the run shell's create-then-verify
/// rule: `session_exists` first (a benign re-answer), spawn, then verify again —
/// a concurrent start may have won the `new-session`, and a spawn failure after
/// our own reservation event must read as an error, not a silent success (the
/// projection ignores `ManagerStarted`; the wire's `has_manager` stays the
/// observed tmux fact).
pub async fn ensure_run_manager(
    state: &Arc<Runs>,
    run_id: &str,
    run_state: &RunState,
    actor: &Actor,
    first_message: Option<&str>,
) -> Result<bool, (StatusCode, serde_json::Value)> {
    // API 0.46: nothing of a waiting Run starts before a Runner takes it;
    // CORE-441: nor of a Run before its Runner has prepared it.
    if run_state.status == crate::domain::state::RunStatus::WaitingForRunner {
        return Err((
            StatusCode::CONFLICT,
            serde_json::json!({
                "error": "this run waits for a Runner: nothing starts before a Runner takes it"
            }),
        ));
    }
    if run_state.status == crate::domain::state::RunStatus::Preparing {
        return Err((
            StatusCode::CONFLICT,
            serde_json::json!({
                "error": "this run is being prepared on its Runner: nothing starts before it is ready there"
            }),
        ));
    }
    // ADR-0133: a Run set aside resumes when someone writes to its Manager.
    if run_state.affectation.set_aside.is_some() {
        let cause = crate::application::set_aside::resume::ResumeCause::Manager;
        if let Err(error) = Box::pin(state.resume_now(run_id, cause)).await {
            return Err((StatusCode::CONFLICT, serde_json::json!({ "error": error })));
        }
    }
    let session_name = pdo_session::domain::names::manager_session_name(run_id);
    let runner = state.runner();
    if runner.session_alive(&session_name) {
        return Ok(false);
    }

    // The manager works in the Run's worktree; an archived/cleaned Run has none
    // left, and a session spawned into a dead cwd would only fail at tmux.
    let worktree_dir = crate::application::paths::run_worktree(state, run_state);
    if !worktree_dir.exists() {
        return Err((
            StatusCode::CONFLICT,
            serde_json::json!({
                "error": "this run's worktree no longer exists (archived or cleaned) — there is nothing for a manager to work in"
            }),
        ));
    }

    // The preparation of a Run just created is its own to finish: not competed with.
    if !run_state.status.is_terminal() {
        if let Some(reason) = run_state.sandbox_spawn_block() {
            let body = serde_json::json!({ "error": reason });
            return Err((StatusCode::CONFLICT, body));
        }
    }
    // Ended set aside, it is on no Runner: its Manager starts on the one that
    // takes the Run, never on the daemon's machine.
    let placed = Box::pin(place_again(state, run_state.clone()))
        .await
        .map_err(|Refusal { status, body }| (status, body))?;
    let rearmed = Box::pin(rearm_sandbox(state, placed))
        .await
        .map_err(|Refusal { status, body }| (status, body))?;

    // The create path's name_hint discipline, reconstructed from the projected
    // state: a placeholder name derives from the input when there is one (else
    // carries the best-effort rename), a named Run is left alone.
    let name_hint = name_hint_of(run_state);

    let started = spawn_manager_session(
        state,
        run_id,
        &worktree_dir,
        name_hint,
        !run_state.sandbox.is_off(),
        Some(actor.clone()),
        first_message,
    )
    .await;

    // Create-then-verify (the run shell's benign-race rule).
    let up = runner.session_alive(&session_name);
    // Its container stays up only with the Manager in it.
    rearmed.settle().await;
    if !up {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            serde_json::json!({
                "error": "the manager tmux session did not come up (see the daemon logs)"
            }),
        ));
    }
    Ok(started)
}
