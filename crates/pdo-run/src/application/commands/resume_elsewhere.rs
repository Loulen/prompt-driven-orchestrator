//! A node whose provided Runner was lost resumes its conversation on the
//! Runner its Run moved to (ADR-0133): its Point de reprise restored there,
//! its conversation sent from the daemon's mirror, and the retry of such a
//! node (« Relaunch node ») answered by that resumption.

use super::recover::conversation_on_disk;
use super::*;
use crate::domain::recovery::{Conversation, RestoredFrom};

/// A `recover_node` refusal of a node whose Run could not move, or whose
/// sub-worktree could not be made again on its new Runner.
pub(super) fn relaunch_refused(message: &str) -> Response {
    super::recover::recover_conflict(
        crate::domain::recovery::RecoveryMechanism::RestartWithArtifacts,
        "relaunch_refused",
        message,
    )
}

/// A node whose Runner was lost, its Run moved (`moved`, or by an earlier
/// relaunch) to the provided Runner it is on now (ADR-0133): its isolated
/// sub-worktree made there again and its Point de reprise restored in it;
/// then, when its harness resumes by identity and the daemon's mirror holds
/// its conversation, that conversation sent there. `SentFromMirror` with the
/// message the resumed agent reads first when it was sent; `OnLostRunner`
/// when the node restarts (the Run went back to the embedded Runner, nothing
/// to send). The refusal when the sub-worktree cannot be made again.
pub(super) async fn resume_elsewhere(
    state: &Runs,
    events: &[event::Event],
    run_state: &state::RunState,
    descriptor: &pdo_harness::registry::HarnessDescriptor,
    node_id: &str,
    iter: i64,
    moved: Option<crate::application::affectation::Moved>,
) -> Result<(Conversation, Option<String>), Box<Response>> {
    let restart = Ok((Conversation::OnLostRunner, None));
    let run_id = &run_state.run_id;
    // The Runner may have come back while this relaunch waited for the Run's
    // turn (CORE-502): its node then runs on again there, and relaunching it
    // would stop the session it just got back.
    if moved.is_none() && runs_again(state, run_id, node_id).await {
        return Err(Box::new(relaunch_refused(
            "its Runner came back meanwhile and the node runs on again there: nothing relaunched",
        )));
    }
    if state.runners().runner_of(run_id).is_none() {
        return restart;
    }
    let isolated =
        crate::application::node::launch::node_run_isolation(events, run_state, node_id, iter);
    let restored = crate::application::resume_point::restore_isolated_node(
        state, events, run_state, node_id, iter,
    )
    .await
    .map_err(|message| Box::new(relaunch_refused(&message)))?;
    let Some(session_id) =
        crate::application::node::launch::find_launch_session_id(events, node_id, iter)
    else {
        return restart;
    };
    if !descriptor.can_resume()
        || conversation_on_disk(state, events, run_state, node_id, iter) != Conversation::OnDisk
    {
        return restart;
    }
    let working_dir =
        crate::application::paths::node_working_dir(state, run_state, node_id, iter, isolated);
    let runners = state.runners().clone();
    let query = pdo_runner::domain::contract::ConversationQuery {
        run_id: run_id.clone(),
        harness: descriptor.name.clone(),
        working_dir,
        claude_root: crate::application::node::launch::find_launch_claude_root(
            events, node_id, iter,
        ),
        session_id: Some(session_id),
    };
    let sent = tokio::task::spawn_blocking(move || runners.send_conversation(&query)).await;
    match sent {
        Ok(Ok(true)) => {}
        Ok(Ok(false)) => return restart,
        Ok(Err(e)) => {
            warn!("recover_node: {node_id} iter {iter}'s conversation not sent to its new Runner: {e:#}");
            return restart;
        }
        Err(e) => {
            warn!("recover_node: {node_id} iter {iter}'s conversation not sent to its new Runner: {e}");
            return restart;
        }
    }
    let shared = moved.as_ref().map(|m| m.resume_point.clone());
    let from_point = match (isolated, &restored, &shared) {
        (true, Some(commit), _) | (false, _, Some(Some(commit))) => {
            RestoredFrom::ResumePoint(commit)
        }
        (true, None, _) | (false, _, Some(None)) => RestoredFrom::LastPush,
        (false, _, None) => RestoredFrom::EarlierRelaunch,
    };
    let from = match moved {
        Some(m) => m.from,
        None => crate::application::affectation::runner_lost_by(events, node_id, iter)
            .map(|id| {
                state
                    .runners()
                    .name_of(&pdo_extension_api::RunnerId::new(id))
            })
            .unwrap_or_else(|| "unknown".to_string()),
    };
    let now_on = state
        .runners()
        .runner_of(run_id)
        .map(|id| state.runners().name_of(&id));
    let text =
        crate::domain::recovery::resumed_after_lost_runner(&from, now_on.as_deref(), from_point);
    Ok((
        Conversation::SentFromMirror,
        Some(pdo_harness::steering::runtime_message(&text)),
    ))
}

/// Whether a retry of `node_id` should resume it rather than start it again
/// (ADR-0133): its iteration was interrupted by the loss of its provided
/// Runner, its frozen harness resumes by identity, and the daemon's mirror
/// holds its conversation.
async fn resumes_after_its_runner_lost(
    state: &Runs,
    events: &[event::Event],
    run_state: &state::RunState,
    node_id: &str,
    iter: i64,
) -> bool {
    let interrupted = run_state
        .nodes
        .get(node_id)
        .is_some_and(|ns| ns.status == state::NodeStatus::Interrupted && ns.iter == iter);
    if !interrupted
        || !state.runners().has_provider()
        || !crate::application::affectation::iteration_lost_its_runner(events, node_id, iter)
        || crate::application::node::launch::find_launch_session_id(events, node_id, iter).is_none()
    {
        return false;
    }
    let home = state.runner().host_home();
    let resumes = match crate::application::node::launch::find_launch_harness(events, node_id, iter)
    {
        Some(name) => pdo_harness::adapters::descriptor_file::load(&home)
            .resolve(&name)
            .is_some_and(|d| d.can_resume()),
        None => true,
    };
    resumes && conversation_on_disk(state, events, run_state, node_id, iter) == Conversation::OnDisk
}

/// The retry of a node whose Runner was lost (« Relaunch node »), when it
/// resumes its conversation on its new Runner instead of starting afresh
/// (ADR-0133): [`recover_node`] on its iteration, answered in a retry's
/// shape (`iter`, nothing invalidated). `None` when it is an ordinary retry.
pub(super) async fn retry_as_resume(
    state: Arc<Runs>,
    run_id: &str,
    node_id: &str,
) -> Option<Response> {
    let events = load_events(&state, run_id).await.ok()?;
    let run_state = projection::project(&events)?;
    let iter = run_state.nodes.get(node_id)?.iter;
    if !resumes_after_its_runner_lost(&state, &events, &run_state, node_id, iter).await {
        return None;
    }
    info!("retry of {node_id} in {run_id}: its Runner was lost, its conversation resumes");
    let response = Box::pin(super::recover::recover_node(
        state,
        run_id.to_string(),
        node_id.to_string(),
        iter,
    ))
    .await;
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap_or_default();
    let mut body = match serde_json::from_slice::<serde_json::Value>(&bytes) {
        Ok(serde_json::Value::Object(map)) => map,
        _ => serde_json::Map::new(),
    };
    if !status.is_success() {
        // Refused: told in a retry's shape, as the canvas reads it.
        let message = body
            .get("message")
            .and_then(|m| m.as_str())
            .map(String::from)
            .unwrap_or_else(|| String::from_utf8_lossy(&bytes).into_owned());
        let refusal = crate::domain::retry_verdict::RetryRefusal::RetryRejected {
            message,
            session_killed: false,
        };
        return Some(crate::adapters::http::verdicts::retry_response(
            &crate::domain::retry_verdict::RetryVerdict::Refused(refusal),
        ));
    }
    body.insert("ok".into(), true.into());
    body.insert("iter".into(), iter.into());
    body.insert("invalidated".into(), serde_json::json!([]));
    Some((status, Json(serde_json::Value::Object(body))).into_response())
}

/// Whether `node_id` of `run_id` runs again, as its journal says now: a
/// Runner back with its session reattached it (CORE-502).
async fn runs_again(state: &Runs, run_id: &str, node_id: &str) -> bool {
    let Ok(events) = crate::application::events::load_events(state, run_id).await else {
        return false;
    };
    crate::domain::projection::project(&events)
        .and_then(|run| run.nodes.get(node_id).map(|n| n.status.holds_session()))
        .unwrap_or(false)
}
