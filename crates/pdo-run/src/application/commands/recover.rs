//! `recover_node`: recovering an `Interrupted` node (ADR-0049 §3), « Reopen » on
//! its panel — re-attach the same session when its harness can resume, restart
//! it with its partial artifacts otherwise. An agent still alive whose outputs
//! were refused is told why instead ([`super::recover_live`]).

use super::conversation::{conversation_in_mirror, conversation_on_disk, conversation_on_runner};
use super::recover_answer::{recover_conflict, recover_response, with_recovery};
use super::recover_live::{hand_back, session_left_alive};
use super::*;
use crate::application::node::spawn::{give_up, HARNESS_BINARY_MISSING_CODE};
use crate::domain::recovery::{no_session_ran, Conversation, RecoveryMechanism, Standing};
use crate::domain::refused_work::RefusedWork;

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
            RecoveryMechanism::Reattach,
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
        return recover_conflict(RecoveryMechanism::Reattach, "recover_refused", &message);
    }
    // Written by the mechanism once it is admitted, with the re-open of an ended
    // Run: a refused recovery leaves the Run as it was (ADR-0037 §3). It names
    // the mechanism, so the automatic fallback is legible in the log.
    let audit = |mechanism: RecoveryMechanism, reason: Option<&str>| event::Event {
        kind: event::EventKind::CommandIssued,
        payload: Some(serde_json::json!({
            "command": "recover_node",
            "node_id": node_id,
            "iter": iter,
            "mechanism": mechanism.as_str(),
            "reason": reason,
        })),
        ..started_again.clone()
    };
    let runner_now = run_state.affectation.runner.as_deref();
    let left = crate::domain::departure::left_since_it_ran(&events, &node_id, iter, runner_now);
    let mut moving = left.is_some() || super::resume_elsewhere::must_move(&events, &node_id, iter);
    let standing = Standing::of(&events, &run_state, &node_id, iter);
    let left_alive = session_left_alive(&state, &events, &run_state, &node_id, iter);
    if let (false, true, Standing::Refused(work @ RefusedWork::Outputs(_))) =
        (moving, left_alive, &standing)
    {
        let issued = IssuedCommand {
            event: audit(RecoveryMechanism::LiveSession, None),
            on_ended,
        };
        return hand_back(&state, &events, &run_id, (&node_id, iter), work, issued).await;
    }
    // A name that WAS frozen but no longer resolves is resumed by nothing — never
    // a silent `claude` relaunch in this node's worktree: the restart resolves
    // the harness again, from the pipeline. A row with NO frozen harness keeps
    // the `claude` floor, which `can_resume`.
    let harness_home_root = state.runner().host_home();
    let frozen = crate::application::node::launch::find_launch_harness(&events, &node_id, iter);
    let descriptor = match frozen.as_deref() {
        Some(name) => {
            pdo_harness::adapters::descriptor_file::load(&harness_home_root).resolve(name)
        }
        None => Some(pdo_harness::registry::claude()),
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
    // Nothing to resume on a harness PDO reads no conversation of either.
    if found == Conversation::Unknown && no_session_ran(&events, &node_id, iter) {
        found = Conversation::Missing;
    }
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
    let resumed = if moving {
        super::resume_elsewhere::resume_elsewhere(
            &state,
            &events,
            &run_state,
            descriptor.as_ref(),
            node,
            (found, &standing),
            (left, moved),
        )
        .await
    } else {
        super::resume_elsewhere::resume_in_place(
            &state,
            &events,
            &run_state,
            descriptor.as_ref(),
            node,
            (found, &standing),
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
    let can_resume = descriptor.as_ref().is_some_and(|d| d.can_resume());
    let mechanism = crate::domain::recovery::choose_recovery(can_resume, conversation);
    let reason = match descriptor {
        Some(_) => crate::domain::recovery::fallback_reason(can_resume, conversation),
        None => Some(crate::domain::recovery::HARNESS_NO_LONGER_KNOWN),
    };
    let cmd_event = audit(mechanism, reason);
    match mechanism {
        RecoveryMechanism::RestartWithArtifacts => {
            // The automatic fallback: a fresh agent handed the partial
            // artifacts as input, reusing the sub-worktree in place so the
            // partial work is never overwritten.
            info!(
                "recover_node: {node_id} iter {iter} in {run_id} -> restart_with_artifacts ({})",
                reason.unwrap_or("its conversation cannot be read")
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
        RecoveryMechanism::Reattach | RecoveryMechanism::LiveSession => {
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
            // A session its interruption left alive is stopped by the resume.
            let reentry = Reentry::replacing_a_session(moving || left_alive);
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
            // Told on its banner too, whatever interrupted it before.
            if let ReattachOutcome::HarnessMissing { reason } = &outcome {
                let code = HARNESS_BINARY_MISSING_CODE;
                give_up(&state, &run_id, &node_id, iter, code, reason).await;
            }
            match outcome {
                ReattachOutcome::Resumed => rearmed.mark_ready(&state).await,
                _ => rearmed.settle().await,
            }
            recover_response(mechanism, &run_id, &node_id, iter, outcome)
        }
    }
}
