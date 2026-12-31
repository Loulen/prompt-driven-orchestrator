//! The one recovery that sends a message to a live session (CORE-763): PDO
//! refused the outputs of an agent, which waits at its prompt, its
//! conversation intact. Its node runs again, and it is told what to fix;
//! nothing is stopped nor resumed.

use super::recover_answer::recover_response;
use super::*;
use crate::application::node::lives_on::lives_on;
use crate::application::node::reattach::{enter_tentative, Reentry};
use crate::domain::recovery::RecoveryMechanism;
use crate::domain::refused_work::RefusedWork;
use pdo_session::domain::names::node_session_name;

/// Whether the interruption of `(node_id, iter)` left its session alive: a
/// refusal stops none (outputs) or stops it later (a conflict, a delivery).
/// It may wait for the Runner's answer.
pub(super) fn session_left_alive(
    state: &Runs,
    events: &[event::Event],
    run_state: &state::RunState,
    node_id: &str,
    iter: i64,
) -> bool {
    let node = run_state.nodes.get(node_id);
    let interrupted =
        node.and_then(|node| node.lap_status(iter)) == Some(&state::NodeStatus::Interrupted);
    let run_id = &run_state.run_id;
    let key = crate::domain::attempt::current_key(events, run_id, node_id, iter);
    interrupted && lives_on(state, &key, &node_session_name(run_id, node_id, iter))
}

/// Give the refused `work` back to its agent, alive: its Tentative goes on
/// (its clock too), then the agent reads why it was refused. In that order, so
/// that it may complete at once. `issued` is written with the start, so a
/// refusal (the session cap) changes nothing.
pub(super) async fn hand_back(
    state: &Runs,
    events: &[event::Event],
    run_id: &str,
    node: (&str, i64),
    work: &RefusedWork,
    issued: IssuedCommand,
) -> Response {
    let (node_id, iter) = node;
    let entered = enter_tentative(
        state,
        events,
        run_id,
        node,
        Reentry::SessionBack,
        None,
        Some(issued),
    )
    .await;
    if let Err(refused) = entered {
        let mechanism = RecoveryMechanism::LiveSession;
        return recover_response(mechanism, run_id, node_id, iter, refused);
    }
    let session = node_session_name(run_id, node_id, iter);
    state.runner().send_message(&session, &work.told());
    info!("recover_node: {node_id} iter {iter} in {run_id} told why its outputs were refused");
    Json(serde_json::json!({
        "ok": true,
        "mechanism": RecoveryMechanism::LiveSession.as_str(),
        "told": [{ "node_id": node_id, "iter": iter }],
    }))
    .into_response()
}
