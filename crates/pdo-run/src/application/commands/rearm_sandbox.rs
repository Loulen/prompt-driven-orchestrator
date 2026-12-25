//! The container of a sandboxed Run, brought up again by a resume or a reopen
//! before either writes anything: a gesture its sandbox refuses leaves the Run
//! as it was, ended or paused.

use std::collections::HashSet;
use std::sync::Mutex;

use pdo_session::domain::names::{manager_session_name, shell_session_name};

use super::*;
use crate::application::sandbox_prep::remove_sandbox_container_best_effort;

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
struct Claim {
    state: Arc<Runs>,
    run_id: String,
}

impl Claim {
    /// `None` when another gesture is already at it.
    fn take(state: &Arc<Runs>, run_id: &str) -> Option<Self> {
        let first = state.rearming.runs().insert(run_id.to_string());
        first.then(|| Self {
            state: state.clone(),
            run_id: run_id.to_string(),
        })
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        self.state.rearming.runs().remove(&self.run_id);
    }
}

fn refused(status: StatusCode, body: serde_json::Value) -> Box<Response> {
    Box::new((status, Json(body)).into_response())
}

/// A Run whose container is up, or that has none.
pub(super) struct Rearmed {
    /// The Run as it stands now.
    pub run_state: state::RunState,
    claim: Option<Claim>,
}

impl Rearmed {
    /// Record that the container is there, or the spawn precondition refuses
    /// every node the gesture proposes. To call once the gesture has written its
    /// event. Load-bearing for a Run that failed *during* its own preparation:
    /// resuming it is the only way out. Written only when the Run is actually
    /// blocked, so a routine resume adds no no-op event.
    pub(super) async fn mark_ready(self, state: &Runs) {
        if self.claim.is_some() && self.run_state.sandbox_spawn_block().is_some() {
            mark_sandbox_prep_ready(state, &self.run_state.run_id).await;
        }
    }
}

/// The preparation failed, maybe with the container up (it does not reach the
/// daemon). The end-of-run tidy of an ended Run is behind it: stop its
/// container here, or it idles until the archive. Left alone while the Run
/// lives (a paused one may have nodes in it), or while its shell or its
/// Pipeline Manager, which run in it, are open.
async fn put_down(state: &Runs, run_id: &str) {
    let status = match load_projected(state, run_id).await {
        Ok((_, now)) => now.status,
        Err(refusal) => {
            if refusal.status() == StatusCode::NOT_FOUND {
                remove_sandbox_container_best_effort(state, run_id);
            }
            return;
        }
    };
    if status == state::RunStatus::Archived {
        remove_sandbox_container_best_effort(state, run_id);
        return;
    }
    let runner = state.runner();
    let occupied = [shell_session_name(run_id), manager_session_name(run_id)]
        .iter()
        .any(|session| runner.session_alive(session));
    if status.is_terminal() && !occupied {
        runner.stop_container(run_id).await;
    }
}

/// Bring the container of `run_state` up again, before the scheduler `docker
/// exec`s into it: created without `--restart`, and skipped by the boot
/// recovery on a terminal Run, it is down after a host reboot. Fails
/// EXPLICITLY, never a silent host fallback. `Err`: the refusal, nothing
/// written.
pub(super) async fn rearm_sandbox(
    state: &Arc<Runs>,
    run_state: state::RunState,
) -> Result<Rearmed, Box<Response>> {
    if run_state.sandbox.is_off() {
        return Ok(Rearmed {
            run_state,
            claim: None,
        });
    }
    let run_id = run_state.run_id.clone();
    let Some(claim) = Claim::take(state, &run_id) else {
        return Err(refused(
            StatusCode::CONFLICT,
            serde_json::json!({
                "error": "sandbox_prep_in_progress",
                "message": format!(
                    "the sandbox of run {run_id} is already being prepared: wait for it"
                ),
            }),
        ));
    };
    let asked_on = run_state.status.clone();
    // On its own task: a caller that gives up on a long build drops this
    // future, and the claim must last as long as the build does, then as the
    // stop of a container it leaves up: the next gesture must not find it.
    let prepared = tokio::spawn(async move {
        if let Err(e) = run_sandbox::prepare(&claim.state, &run_state, true).await {
            put_down(&claim.state, &claim.run_id).await;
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
            return Err(refused(
                StatusCode::INTERNAL_SERVER_ERROR,
                serde_json::json!({ "error": format!("sandbox container unavailable: {e}") }),
            ));
        }
    };
    let run_state = match load_projected(state, &run_id).await {
        Ok((_, now)) => now,
        Err(refusal) => {
            // Forgotten meanwhile: no Run is left to own the container.
            if refusal.status() == StatusCode::NOT_FOUND {
                remove_sandbox_container_best_effort(state, &run_id);
            }
            return Err(refusal);
        }
    };
    // Stopped or archived while its container came up: this gesture must not
    // undo that later one, nor leave a container behind.
    if run_state.status.is_terminal() && run_state.status != asked_on {
        remove_sandbox_container_best_effort(state, &run_id);
        return Err(refused(
            StatusCode::CONFLICT,
            serde_json::json!({
                "error": "run_ended_meanwhile",
                "message": format!(
                    "run {run_id} became {:?} while its sandbox was prepared: nothing done",
                    run_state.status
                ),
            }),
        ));
    }
    Ok(Rearmed {
        run_state,
        claim: Some(claim),
    })
}
