//! `recover_node`: recovering an `Interrupted` node (ADR-0049 §3) — re-attach
//! the same session when its harness can resume, restart it with its partial
//! artifacts otherwise.

use super::conversation::{conversation_in_mirror, conversation_on_disk, conversation_on_runner};
use super::*;

/// A `recover_node` refusal in the ADR-0035 §3 shape, plus the chosen `mechanism`.
/// `409`, never a `2xx` that would pretend a re-attach happened.
pub(super) fn recover_conflict(
    mechanism: crate::domain::recovery::RecoveryMechanism,
    slug: &str,
    message: &str,
) -> Response {
    (
        StatusCode::CONFLICT,
        Json(serde_json::json!({
            "error": slug,
            "recoverable": true,
            "mechanism": mechanism.as_str(),
            "message": message,
        })),
    )
        .into_response()
}

/// Render a re-attach [`pdo_session::domain::pane::ReattachOutcome`] as the `recover_node` response.
/// Only reached on the [`crate::domain::recovery::RecoveryMechanism::Reattach`] branch —
/// the restart-with-artifacts branch forwards `restart_node`'s own response.
pub(super) fn recover_response(
    mechanism: crate::domain::recovery::RecoveryMechanism,
    run_id: &str,
    node_id: &str,
    iter: i64,
    outcome: pdo_session::domain::pane::ReattachOutcome,
) -> Response {
    use pdo_session::domain::pane::ReattachOutcome;
    match outcome {
        ReattachOutcome::Resumed => {
            info!("recover_node: re-attached {node_id} iter {iter} in run {run_id}");
            (
                StatusCode::OK,
                Json(serde_json::json!({
                    "ok": true,
                    "mechanism": mechanism.as_str(),
                    "reattached": [{ "node_id": node_id, "iter": iter }],
                })),
            )
                .into_response()
        }
        // Nothing queues a re-attach (no `NodeWaiting` is written), so the cap is
        // a refusal, never a `2xx` (ADR-0037 §2).
        ReattachOutcome::CapReached { live, cap } => recover_conflict(
            mechanism,
            "session_cap_reached",
            &format!(
                "session cap reached ({live}/{cap}): {node_id} iter {iter} was not re-attached — \
                 recover it again once a session ends"
            ),
        ),
        // Honest `409`s, never a silent success. `CannotResume` is unreachable here
        // (this branch was chosen because the harness CAN resume) but is mapped for
        // exhaustiveness.
        ReattachOutcome::ScriptNode => recover_conflict(
            mechanism,
            "script_not_resumable",
            "a script node runs deterministic bash, not an LLM session — it cannot be \
             re-attached (#248, ADR-0017)",
        ),
        ReattachOutcome::WorkingDirMissing => recover_conflict(
            mechanism,
            "worktree_missing",
            "the node's working directory is gone — nothing to re-enter",
        ),
        ReattachOutcome::CannotResume => recover_conflict(
            mechanism,
            "harness_cannot_resume",
            "the frozen harness declares no resume tail (ADR-0045)",
        ),
        // The mechanism choice above already refuses a gone frozen harness, so this
        // is normally unreachable — mapped for exhaustiveness.
        ReattachOutcome::FrozenHarnessGone { harness } => recover_conflict(
            mechanism,
            "frozen_harness_gone",
            &format!(
                "this node's frozen harness '{harness}' no longer resolves; claude is not \
                 relaunched in its place"
            ),
        ),
        ReattachOutcome::TraceRefused { error } => {
            recover_conflict(mechanism, "reattach_refused", &error)
        }
        ReattachOutcome::ResumeFailed { error } => {
            recover_conflict(mechanism, "reattach_failed", &error)
        }
    }
}

/// The restart's own answer, plus the mechanism that ran and, for a fallback a
/// resuming harness did not ask for, why. A refusal is forwarded untouched.
async fn with_recovery(
    response: Response,
    mechanism: crate::domain::recovery::RecoveryMechanism,
    reason: Option<&str>,
) -> Response {
    if !response.status().is_success() {
        return response;
    }
    let status = response.status();
    let Ok(bytes) = axum::body::to_bytes(response.into_body(), 1 << 20).await else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            "error: unreadable restart response",
        )
            .into_response();
    };
    let mut body = match serde_json::from_slice::<serde_json::Value>(&bytes) {
        Ok(serde_json::Value::Object(map)) => map,
        _ => return (status, bytes).into_response(),
    };
    body.insert("mechanism".into(), mechanism.as_str().into());
    if let Some(reason) = reason {
        body.insert("reason".into(), reason.into());
    }
    (status, Json(serde_json::Value::Object(body))).into_response()
}

pub(super) async fn recover_node(
    state: Arc<Runs>,
    run_id: String,
    node_id: String,
    iter: i64,
    on_ended: OnEndedRun,
) -> Response {
    // ADR-0049 §3: the mechanism is chosen off the node's FROZEN harness,
    // never the YAML's — re-attach in place when it `can_resume()`, else fall
    // back AUTOMATICALLY to restart-with-artifacts. The fallback is not a
    // second human decision.
    let events = match load_events(&state, &run_id).await {
        Ok(e) => e,
        Err(e) => {
            return (StatusCode::INTERNAL_SERVER_ERROR, format!("error: {e}")).into_response();
        }
    };
    let Some(run_state) = projection::project(&events) else {
        return (StatusCode::NOT_FOUND, "run not found").into_response();
    };
    // ADR-0133: nothing starts in a Run set aside. Said before anything is
    // written, not by the spawn once the Run is re-opened (CORE-737).
    if run_state.affectation.set_aside.is_some() {
        info!("recover_node refused for {node_id} iter {iter} in {run_id}: the Run is set aside");
        return recover_conflict(
            crate::domain::recovery::RecoveryMechanism::Reattach,
            "recover_refused",
            crate::domain::set_aside::HOLDS_ITS_NODES,
        );
    }
    // Both mechanisms start the iteration again, so the guard a start meets is
    // asked first, against a preview of the embedded re-open: a recovery it
    // refuses (an iteration already completed) leaves the Run as it was, with
    // neither the re-open nor the audit below written.
    let started_again = event::Event {
        id: None,
        run_id: run_id.clone(),
        ts: pdo_kernel::clock::now_iso(),
        kind: event::EventKind::NodeStarted,
        node_id: Some(node_id.clone()),
        iter: Some(iter),
        payload: None,
    };
    let preview = crate::application::reopen::preview_reopen(&events, run_state.clone());
    if let transition_guard::Verdict::Reject { reason } =
        transition_guard::validate_transition(Some(&preview), &started_again)
    {
        let message = reason.to_string();
        warn!("recover_node refused for {node_id} iter {iter} in {run_id}: {message}");
        return recover_conflict(
            crate::domain::recovery::RecoveryMechanism::Reattach,
            "recover_refused",
            &message,
        );
    }
    // A name that WAS frozen but no longer resolves REFUSES — never a silent
    // `claude` relaunch in this node's worktree. A row with NO frozen harness
    // keeps the `claude` floor, which `can_resume`.
    let harness_home_root = state.runner().host_home();
    let descriptor =
        match crate::application::node::launch::find_launch_harness(&events, &node_id, iter)
            .as_deref()
        {
            Some(name) => {
                match pdo_harness::adapters::descriptor_file::load(&harness_home_root).resolve(name)
                {
                    Some(d) => d,
                    None => {
                        return recover_conflict(
                            crate::domain::recovery::RecoveryMechanism::Reattach,
                            "frozen_harness_gone",
                            &format!(
                                "this node's frozen harness '{name}' no longer resolves \
                             (embedded name dropped or disk descriptor removed); claude is \
                             not relaunched in its place — restore its descriptor, or \
                             retry the node to start fresh"
                            ),
                        );
                    }
                }
            }
            None => pdo_harness::registry::claude(),
        };
    // A resume of a conversation that was never written dies at once (`claude
    // --resume` answers « No conversation found » and exits): the node is
    // restarted instead, and the response says why.
    // CORE-388, ADR-0133: a node whose Runner was lost moves to the Runner of
    // a new Affectation, and resumes there when it can (`resume_elsewhere`);
    // CORE-737: so does one whose Run already left the Runner it ran on.
    // CORE-528: the conversation is looked for first, where the node ran —
    // the daemon's mirror when the Run left that Runner or must leave it, else
    // that Runner still there — and only then is the Run assigned again.
    let runner_now = run_state.affectation.runner.as_deref();
    let left = crate::domain::departure::left_since_it_ran(&events, &node_id, iter, runner_now);
    let mut moving = left.is_some() || super::resume_elsewhere::must_move(&events, &node_id, iter);
    let mut found = if moving {
        conversation_in_mirror(&state, &events, &run_state, &node_id, iter)
    // CORE-401: a node of a Run on a provided Runner still connected resumes
    // its conversation there, if that Runner has one.
    } else if let Some(on_runner) =
        conversation_on_runner(&state, &events, &run_state, &node_id, iter).await
    {
        on_runner
    } else {
        conversation_on_disk(&state, &events, &run_state, &node_id, iter)
    };
    let moved = match Box::pin(state.relaunch_elsewhere(&run_id)).await {
        Ok(moved) => moved,
        Err(message) => return super::resume_elsewhere::relaunch_refused(&message),
    };
    // Its Runner declared lost meanwhile: the Run moved all the same, and
    // what the old Runner said of the conversation no longer holds.
    if moved.is_some() && !moving {
        moving = true;
        found = conversation_in_mirror(&state, &events, &run_state, &node_id, iter);
    }
    let node = (node_id.as_str(), iter);
    let standing = crate::domain::recovery::Standing::of(&events, &run_state, &node_id, iter);
    let resumed = if moving {
        super::resume_elsewhere::resume_elsewhere(
            &state,
            &events,
            &run_state,
            &descriptor,
            node,
            found,
            (left, moved),
            &standing,
        )
        .await
    } else {
        super::resume_elsewhere::resume_in_place(
            &state,
            &events,
            &run_state,
            &descriptor,
            node,
            found,
            &standing,
        )
        .await
    };
    let resumed = match resumed {
        Ok(resumed) => resumed,
        Err(refused) => return *refused,
    };
    let super::resume_elsewhere::Resumed {
        conversation,
        first_message,
        launch,
    } = resumed;
    let mechanism = crate::domain::recovery::choose_recovery(descriptor.can_resume(), conversation);
    let reason = crate::domain::recovery::fallback_reason(descriptor.can_resume(), conversation);

    // Audit the intent, naming the mechanism so the automatic fallback is
    // legible in the log (parity with the other arms' `CommandIssued`). Written
    // by the mechanism once it is admitted, with the re-open of an ended Run: a
    // refused recovery leaves the Run as it was (ADR-0037 §3).
    let cmd_event = event::Event {
        id: None,
        run_id: run_id.clone(),
        ts: pdo_kernel::clock::now_iso(),
        kind: event::EventKind::CommandIssued,
        node_id: Some(node_id.clone()),
        iter: Some(iter),
        payload: Some(serde_json::json!({
            "command": "recover_node",
            "node_id": node_id,
            "iter": iter,
            "mechanism": mechanism.as_str(),
            "reason": reason,
        })),
    };
    match mechanism {
        crate::domain::recovery::RecoveryMechanism::RestartWithArtifacts => {
            // The automatic fallback: a fresh agent handed the partial
            // artifacts as input, reusing the sub-worktree in place so the
            // partial work is never overwritten.
            info!(
                "recover_node: {node_id} iter {iter} in {run_id} -> restart_with_artifacts ({})",
                reason.unwrap_or("harness cannot resume")
            );
            // On its own task, not polled inside this one: nested in the
            // recover arm of `dispatch`, a second `dispatch` overflowed the stack
            // of a debug build — the fallback had never been exercised.
            // Still this gesture's own: its events name its Actor.
            let restarted = match tokio::spawn(crate::application::gesture::carried(
                super::restart::restart_node(
                    state,
                    run_id,
                    node_id,
                    iter,
                    Some(cmd_event),
                    on_ended,
                ),
            ))
            .await
            {
                Ok(response) => response,
                Err(e) => {
                    return (StatusCode::INTERNAL_SERVER_ERROR, format!("error: {e}"))
                        .into_response();
                }
            };
            with_recovery(restarted, mechanism, reason).await
        }
        crate::domain::recovery::RecoveryMechanism::Reattach => {
            // The optimal path: re-attach the session in place, without
            // re-driving the run (as a new Tentative on another Runner). The
            // log is read again: the move to another Runner writes in it.
            let events = match load_events(&state, &run_id).await {
                Ok(e) => e,
                Err(e) => {
                    return (StatusCode::INTERNAL_SERVER_ERROR, format!("error: {e}"))
                        .into_response();
                }
            };
            let run_state = projection::project(&events).unwrap_or(run_state);
            use crate::application::node::reattach::{reentry_dir, Reentry};
            if let Err(refused) = reentry_dir(&state, &events, &run_state, &node_id, iter) {
                return recover_response(mechanism, &run_id, &node_id, iter, refused);
            }
            // The other mechanism brings the container up itself.
            let rearmed = match rearm_as(&state, run_state, on_ended).await {
                Ok(rearmed) => rearmed,
                Err(refused) => return refused.into_response(),
            };
            let run_state = rearmed.run_state.clone();
            let repo_root = effective_repo_root(&state, &run_state);
            let reentry = Reentry::after_runner_loss(moving);
            let entered = reentry.key(&events, &run_id, &node_id, iter);
            let outcome = crate::application::node::reattach::reattach_node_session(
                &state,
                &events,
                &run_state,
                &repo_root,
                &run_id,
                &node_id,
                iter,
                &pdo_session::domain::names::node_session_name(&run_id, &node_id, iter),
                first_message,
                reentry,
                launch,
                Some(IssuedCommand {
                    event: cmd_event,
                    on_ended,
                }),
            )
            .await;
            use pdo_session::domain::pane::ReattachOutcome;
            // CORE-563: both wrote the start that lifted its wait.
            if let ReattachOutcome::Resumed | ReattachOutcome::ResumeFailed { .. } = outcome {
                if let Some(wait) = standing.still_waits_for() {
                    state.waits_again(&entered, Some(wait)).await;
                }
            }
            match outcome {
                ReattachOutcome::Resumed => rearmed.mark_ready(&state).await,
                _ => rearmed.settle().await,
            }
            recover_response(mechanism, &run_id, &node_id, iter, outcome)
        }
    }
}
