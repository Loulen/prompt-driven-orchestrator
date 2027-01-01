//! The container of a sandboxed Run, brought up again by a gesture that drives
//! the Run on or starts its Pipeline Manager, before that gesture writes
//! anything: one its sandbox refuses leaves the Run as it was, ended or paused.
//! The end of a Run stops its container (ADR-0136), and so does a host reboot.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use pdo_session::domain::names::{manager_session_name, shell_session_name};
use tracing::warn;

use crate::application::events::{load_events, reload_run_state};
use crate::application::reopen::{embed_reopen_for_targeted_command, needs_reopen, OnEndedRun};
use crate::application::sandbox as run_sandbox;
use crate::application::sandbox_prep::{
    mark_sandbox_prep_ready, remove_sandbox_container_best_effort,
};
use crate::domain::{projection, state};
use crate::Runs;

/// The Runs whose container a gesture is bringing up: one preparation at a
/// time, which may build an image for minutes.
#[derive(Default)]
pub(crate) struct Rearming(Mutex<HashSet<String>>);

impl Rearming {
    fn runs(&self) -> std::sync::MutexGuard<'_, HashSet<String>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Whether a gesture is bringing the container of `run_id` up.
    pub(crate) fn holds(&self, run_id: &str) -> bool {
        self.runs().contains(run_id)
    }
}

/// Held from the start of the preparation until the gesture has written its
/// event: until then the Run still reads ended.
struct Hold {
    state: Arc<Runs>,
    run_id: String,
}

impl Drop for Hold {
    fn drop(&mut self) {
        self.state.rearming.runs().remove(&self.run_id);
    }
}

/// The [`Hold`] of a gesture, and what it owes the container: dropped without
/// a word (its caller left, or it was refused without saying so), it puts the
/// container down as [`Claim::settle`] does, on a task of its own.
struct Claim(Option<Hold>);

impl Claim {
    /// `None` when another gesture is already at it.
    fn take(state: &Arc<Runs>, run_id: &str) -> Option<Self> {
        let first = state.rearming.runs().insert(run_id.to_string());
        first.then(|| {
            Self(Some(Hold {
                state: state.clone(),
                run_id: run_id.to_string(),
            }))
        })
    }

    /// The gesture is done with the container, or has it in use.
    fn release(mut self) {
        self.0.take();
    }

    /// Put the container down if nobody needs it, then release the claim: the
    /// next gesture must not find a container about to stop.
    async fn settle(mut self) {
        if let Some(hold) = self.0.take() {
            put_down(&hold.state, &hold.run_id).await;
        }
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        let Some(hold) = self.0.take() else { return };
        // Without a runtime the daemon is going away: only the hold is given back.
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move { put_down(&hold.state, &hold.run_id).await });
        }
    }
}

/// Why a gesture is refused, nothing written: its status and its JSON body.
#[derive(Debug)]
pub(crate) struct Refusal {
    pub status: StatusCode,
    pub body: serde_json::Value,
}

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        (self.status, Json(self.body)).into_response()
    }
}

impl Refusal {
    fn new(status: StatusCode, body: serde_json::Value) -> Self {
        Self { status, body }
    }

    /// The Run ended before the gesture could drive it again.
    fn run_ended_meanwhile(message: String) -> Self {
        Self::new(
            StatusCode::CONFLICT,
            serde_json::json!({ "error": "run_ended_meanwhile", "message": message }),
        )
    }

    fn internal(error: impl std::fmt::Display) -> Self {
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            serde_json::json!({ "error": format!("error: {error}") }),
        )
    }

    /// Another gesture is bringing the container of `run_id` up.
    pub(crate) fn in_progress(run_id: &str) -> Self {
        Self::new(
            StatusCode::CONFLICT,
            serde_json::json!({
                "error": "sandbox_prep_in_progress",
                "message": format!(
                    "the sandbox of run {run_id} is already being prepared: wait for it"
                ),
            }),
        )
    }
}

/// A Run whose container is up, or that needs none brought up. Every exit of
/// the gesture ends it: [`Rearmed::reopen`] or [`Rearmed::mark_ready`] once the
/// Run is driven again, [`Rearmed::settle`] otherwise.
pub(crate) struct Rearmed {
    /// The Run as it stands now.
    pub run_state: state::RunState,
    claim: Option<Claim>,
}

impl Rearmed {
    /// Write the re-open the gesture embeds (ADR-0049) if the Run still needs
    /// it, then [`Self::mark_ready`]: the Run as re-opened.
    pub(crate) async fn reopen(self, state: &Runs) -> anyhow::Result<state::RunState> {
        let run_id = self.run_state.run_id.clone();
        let ended = self.run_state.clone();
        let reopened = embed_reopen_for_targeted_command(state, &run_id, ended).await?;
        self.mark_ready(state).await;
        Ok(reopened)
    }

    /// [`Self::reopen`], or with [`OnEndedRun::Refuse`] the refusal of a Run
    /// that ended meanwhile, nothing written: its end and its pause are held
    /// back from the read that decides to the write of the re-open.
    pub(crate) async fn reopen_as(
        self,
        state: &Runs,
        on_ended: OnEndedRun,
    ) -> Result<state::RunState, Refusal> {
        if on_ended == OnEndedRun::Reopen {
            return self.reopen(state).await.map_err(Refusal::internal);
        }
        let end_held = state.hold_end().await;
        let reopened = reopen_unless_refused(state, &self.run_state.run_id, on_ended).await;
        drop(end_held);
        match reopened {
            Ok(_) => self.mark_ready(state).await,
            Err(_) => self.settle().await,
        }
        reopened
    }

    /// Record that the container is there, or the spawn precondition refuses
    /// every node the gesture proposes. To call once the gesture has written its
    /// event. Load-bearing for a Run that failed *during* its own preparation:
    /// resuming it is the only way out. Written only when the Run is actually
    /// blocked, so a routine resume adds no no-op event.
    pub(crate) async fn mark_ready(self, state: &Runs) {
        let Some(claim) = self.claim else { return };
        if self.run_state.sandbox_spawn_block().is_some() {
            mark_sandbox_prep_ready(state, &self.run_state.run_id).await;
        }
        claim.release();
    }

    /// The gesture ends without having driven the Run again, refused or not
    /// meant to: its container stops, unless someone is in it.
    pub(crate) async fn settle(self) {
        if let Some(claim) = self.claim {
            claim.settle().await;
        }
    }
}

/// The re-open of [`Rearmed::reopen_as`], asked of the log as it reads now.
async fn reopen_unless_refused(
    state: &Runs,
    run_id: &str,
    on_ended: OnEndedRun,
) -> Result<state::RunState, Refusal> {
    let Some((_, now)) = reload_run_state(state, run_id).await else {
        return Err(Refusal::internal(format!("run {run_id} cannot be read")));
    };
    if let Some(why) = on_ended.refusal(&now) {
        return Err(Refusal::run_ended_meanwhile(why));
    }
    embed_reopen_for_targeted_command(state, run_id, now)
        .await
        .map_err(Refusal::internal)
}

/// The end-of-run tidy of an ended Run is behind it: stop the container a
/// gesture brought up for nothing (it does not reach the daemon, the gesture
/// was refused after it), or it idles until the archive. Left alone while the
/// Run lives (a paused one may have nodes in it), or while its shell or its
/// Pipeline Manager, which run in it, are open.
async fn put_down(state: &Runs, run_id: &str) {
    let status = match load_events(state, run_id).await {
        Ok(events) => projection::project(&events).map(|now| now.status),
        Err(_) => return,
    };
    // Forgotten or archived meanwhile: no Run is left to own the container.
    let Some(status) = status.filter(|s| *s != state::RunStatus::Archived) else {
        remove_sandbox_container_best_effort(state, run_id);
        return;
    };
    let runner = state.runner();
    let occupied = [shell_session_name(run_id), manager_session_name(run_id)]
        .iter()
        .any(|session| runner.session_alive(session));
    if status.is_terminal() && !occupied {
        runner.stop_container(run_id).await;
    }
}

/// A session of the Run was closed: if it had ended, [`put_down`] its
/// container. A gesture already at it decides for the container itself.
pub(crate) async fn put_down_unused(state: &Arc<Runs>, run_id: &str) {
    let Ok(events) = load_events(state, run_id).await else {
        return;
    };
    let ended_in_sandbox = projection::project(&events)
        .is_some_and(|now| now.status.is_terminal() && !now.sandbox.is_off());
    if !ended_in_sandbox {
        return;
    }
    if let Some(claim) = Claim::take(state, run_id) {
        claim.settle().await;
    }
}

/// [`rearm_sandbox`] for a gesture on a node, which embeds a re-open in a Run
/// that needs one: ended, or parked on an incident, maybe left there by an
/// earlier gesture its stopped container killed. To call once nothing else can
/// refuse the gesture, before its first write. A Run driven as it stands has
/// its container, and is left alone.
pub(crate) async fn rearm_to_reopen(
    state: &Arc<Runs>,
    run_state: state::RunState,
) -> Result<Rearmed, Refusal> {
    let reopens = needs_reopen(&run_state);
    rearm_if(state, run_state, reopens).await
}

/// [`rearm_to_reopen`], unless `on_ended` refuses the Run: no container comes
/// up for nothing. [`Rearmed::reopen_as`] asks again.
pub(crate) async fn rearm_as(
    state: &Arc<Runs>,
    run_state: state::RunState,
    on_ended: OnEndedRun,
) -> Result<Rearmed, Refusal> {
    match on_ended.refusal(&run_state) {
        Some(why) => Err(Refusal::run_ended_meanwhile(why)),
        None => rearm_to_reopen(state, run_state).await,
    }
}

/// [`rearm_sandbox`] when the gesture `reopens` the Run by a rule of its own,
/// once the Run has a place ([`place_again`]).
pub(crate) async fn rearm_if(
    state: &Arc<Runs>,
    run_state: state::RunState,
    reopens: bool,
) -> Result<Rearmed, Refusal> {
    if !reopens {
        return Ok(Rearmed {
            run_state,
            claim: None,
        });
    }
    // Boxed: a debug build polls its callers on a small stack.
    let run_state = Box::pin(place_again(state, run_state)).await?;
    Box::pin(rearm_sandbox(state, run_state)).await
}

/// `run_state`, once the Run has a Runner again if it ended set aside
/// ([`Runs::placed_again`]): asked before anything is written, so that a
/// gesture that finds no place leaves the Run ended.
pub(crate) async fn place_again(
    state: &Runs,
    run_state: state::RunState,
) -> Result<state::RunState, Refusal> {
    match state.placed_again(&run_state.run_id).await {
        Ok(false) => Ok(run_state),
        Ok(true) => Ok(reload_run_state(state, &run_state.run_id)
            .await
            .map_or(run_state, |(_, now)| now)),
        Err(message) => Err(Refusal::new(
            StatusCode::CONFLICT,
            serde_json::json!({ "error": "relaunch_refused", "message": message }),
        )),
    }
}

/// Bring the container of `run_state` up again, before a session `docker
/// exec`s into it. Fails EXPLICITLY, never a silent host fallback. `Err`: the
/// refusal, nothing written.
pub(crate) async fn rearm_sandbox(
    state: &Arc<Runs>,
    run_state: state::RunState,
) -> Result<Rearmed, Refusal> {
    if run_state.sandbox.is_off() {
        return Ok(Rearmed {
            run_state,
            claim: None,
        });
    }
    let run_id = run_state.run_id.clone();
    let Some(claim) = Claim::take(state, &run_id) else {
        return Err(Refusal::in_progress(&run_id));
    };
    let asked_on = run_state.status.clone();
    // On its own task: a caller that gives up on a long build drops this
    // future, and the claim must last as long as the build does, then as the
    // stop of a container it leaves up: the next gesture must not find it.
    let preparing = state.clone();
    let prepared = tokio::spawn(async move {
        if let Err(e) = run_sandbox::prepare(&preparing, &run_state, true).await {
            claim.settle().await;
            return Err(format!("{e:#}"));
        }
        Ok(claim)
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    let claim = match prepared {
        Ok(claim) => claim,
        Err(e) => {
            warn!("run {run_id}: its sandbox could not be prepared again: {e}");
            return Err(Refusal::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                serde_json::json!({ "error": format!("sandbox container unavailable: {e}") }),
            ));
        }
    };
    let run_state = match load_events(state, &run_id).await {
        Ok(events) => projection::project(&events),
        Err(e) => {
            claim.settle().await;
            return Err(Refusal::internal(e));
        }
    };
    // Forgotten meanwhile: no Run is left to own the container.
    let Some(run_state) = run_state else {
        remove_sandbox_container_best_effort(state, &run_id);
        claim.release();
        return Err(Refusal::new(
            StatusCode::NOT_FOUND,
            serde_json::json!({ "error": "run not found" }),
        ));
    };
    // Stopped or archived while its container came up: this gesture must not
    // undo that later one, nor leave a container behind.
    if run_state.status.is_terminal() && run_state.status != asked_on {
        remove_sandbox_container_best_effort(state, &run_id);
        claim.release();
        return Err(Refusal::run_ended_meanwhile(format!(
            "run {run_id} became {:?} while its sandbox was prepared: nothing done",
            run_state.status
        )));
    }
    Ok(Rearmed {
        run_state,
        claim: Some(claim),
    })
}
