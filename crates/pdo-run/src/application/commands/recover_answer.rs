//! What `recover_node` answers: the mechanism that ran and why it fell back, or
//! why nothing was recovered.

use super::*;
use crate::domain::recovery::RecoveryMechanism;

/// A `recover_node` refusal in the ADR-0035 §3 shape, plus the chosen `mechanism`.
/// `409`, never a `2xx` that would pretend a re-attach happened.
pub(super) fn recover_conflict(
    mechanism: RecoveryMechanism,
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
/// Only reached on the [`RecoveryMechanism::Reattach`] branch —
/// the restart-with-artifacts branch forwards `restart_node`'s own response.
pub(super) fn recover_response(
    mechanism: RecoveryMechanism,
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
                "session cap reached ({live}/{cap}): {node_id} iter {iter} was not resumed; try \
                 again once a session ends"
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
        // A node whose frozen harness is gone is restarted instead, so this is
        // normally unreachable — mapped for exhaustiveness.
        ReattachOutcome::FrozenHarnessGone { harness } => recover_conflict(
            mechanism,
            "frozen_harness_gone",
            &format!(
                "this node's frozen harness '{harness}' no longer resolves; claude is not \
                 relaunched in its place"
            ),
        ),
        ReattachOutcome::HarnessMissing { reason } => {
            recover_conflict(mechanism, "harness_binary_missing", &reason)
        }
        ReattachOutcome::TraceRefused { error } => {
            recover_conflict(mechanism, "reattach_refused", &error)
        }
        ReattachOutcome::ResumeFailed { error } => {
            recover_conflict(mechanism, "reattach_failed", &error)
        }
    }
}

/// The restart's own answer, plus the mechanism that ran and why its fallback
/// did. A refusal is forwarded untouched.
pub(super) async fn with_recovery(
    response: Response,
    mechanism: RecoveryMechanism,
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
