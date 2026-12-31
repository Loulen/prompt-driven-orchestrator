//! `cancel_run`: the operator gives up on a live Run. It stops launching
//! nodes, every node holding a session is stopped (never failed, ADR-0009),
//! and the Run ends `halted` with the reason « cancelled »: terminal, so it can
//! be retried whole (`retry_all`) or reopened (`reopen_run`). A Run that ends
//! while it is being cancelled keeps its end, and the cancel is refused
//! (CORE-678).
//!
//! Only the pause is written in the request. The rest runs on its own task,
//! which the answer waits for (ADR-0023): an agent may cancel its own Run, and
//! the stop of its session then kills the `pdo` that made the request. The
//! request dies there, the Run is halted all the same (CORE-721).

use super::lifecycle::pause_if_running;
use super::*;
use crate::application::node::primitives::STOPPED_BY_USER;
use crate::application::node::stop_at_work::stop_nodes_at_work;
use crate::application::supervision::detach_terminal_tail;

/// The reason a cancelled Run carries, on its banner and in `pdo run status`.
pub(super) const CANCELLED: &str = "cancelled";

pub(crate) async fn cancel_run(state: Arc<Runs>, run_id: String) -> Response {
    // Paused first: the scheduler launches nothing more while the sessions go,
    // and no longer ends the Run.
    match pause_if_running(&state, &run_id).await {
        Ok(found) => {
            if let Some(refused) = not_live(&found) {
                return refused;
            }
        }
        Err(resp) => return *resp,
    }

    let (answer, answered) = tokio::sync::oneshot::channel::<Response>();
    let (tail_state, tail_run) = (state.clone(), run_id.clone());
    // Still this gesture's own: the stops and the end name its Actor.
    let tail = crate::application::gesture::carried(async move {
        // Nobody listens once the request is gone.
        let _ = answer.send(end_cancelled(&tail_state, &tail_run).await);
    });
    detach_terminal_tail("cancel_run", state, run_id, "the Run".to_string(), tail);
    // An error is a panic of the tail, which it recorded on the Run itself.
    answered.await.unwrap_or_else(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": "the cancel panicked, see the daemon's log" })),
        )
            .into_response()
    })
}

/// Stop what works in the Run `run_id`, just paused by its cancel, end it
/// `halted`, then hand its slots over to the nodes waiting for one.
async fn end_cancelled(state: &Runs, run_id: &str) -> Response {
    // A launch under way when the pause came holds the admission lock until its
    // start is in the log: read the Run again once it is, or its node would be
    // left at work. The pause refuses every later one.
    let launches_held = state.admission_lock.lock().await;
    let (_, run_state) = match load_projected(state, run_id).await {
        Ok(v) => v,
        Err(resp) => return *resp,
    };
    drop(launches_held);
    if let Some(refused) = not_live(&run_state) {
        return refused;
    }

    // A stop the log does not hold would leave the node `running` in a halted
    // Run: answer the error, the Run stays paused, and a second cancel stops
    // what is left.
    let stopped = match stop_nodes_at_work(state, &run_state, STOPPED_BY_USER).await {
        Ok(stopped) => stopped,
        Err(e) => {
            error!("cancel_run: run {run_id}: {e:#}");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": format!("{e:#}") })),
            )
                .into_response();
        }
    };

    let halted = run_event(
        run_id,
        event::EventKind::RunHalted,
        Some(serde_json::json!({ "message": CANCELLED, "command": "cancel_run" })),
    );
    // Asked once more as the end is written: another cancel may have halted the
    // Run while the sessions went.
    let end_held = state.hold_end().await;
    let (_, run_state) = match load_projected(state, run_id).await {
        Ok(v) => v,
        Err(resp) => return *resp,
    };
    if let Some(refused) = not_live(&run_state) {
        return refused;
    }
    if let Err(resp) = append(state, halted).await {
        return *resp;
    }
    drop(end_held);
    // The stopped sessions freed their admission slots.
    retry_waiting_nodes(state).await;

    info!(
        "cancel_run: run {run_id} cancelled, {} node(s) stopped",
        stopped.len()
    );
    (
        StatusCode::OK,
        Json(serde_json::json!({ "status": "halted", "reason": CANCELLED, "stopped": stopped })),
    )
        .into_response()
}

/// The `409` of a Run that is over.
fn not_live(run_state: &state::RunState) -> Option<Response> {
    (!run_state.status.is_live()).then(|| {
        (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": format!("cannot cancel run in {:?} state", run_state.status)
            })),
        )
            .into_response()
    })
}

fn run_event(
    run_id: &str,
    kind: event::EventKind,
    payload: Option<serde_json::Value>,
) -> event::Event {
    event::Event {
        id: None,
        run_id: run_id.to_string(),
        ts: pdo_kernel::clock::now_iso(),
        kind,
        node_id: None,
        iter: None,
        payload,
    }
}

async fn append(state: &Runs, ev: event::Event) -> Result<(), Box<Response>> {
    append_event(state, &ev).await.map(drop).map_err(|e| {
        Box::new(
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": format!("error: {e}") })),
            )
                .into_response(),
        )
    })
}
