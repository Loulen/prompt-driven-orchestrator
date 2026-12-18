//! Retrying the teardown of an archived Run (`retry_teardown`, a Pipeline
//! Manager command): an Archivage incomplet whose cause is fixed is torn down
//! again, in the queue of the teardowns ([`super::queue`]).

use std::sync::Arc;

use axum::extract::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

use crate::application::events::load_projected;
use crate::domain::state::RunStatus;
use crate::Runs;

/// `POST /runs/{run_id}/commands {"kind":"retry_teardown"}`: queue the
/// teardown of `run_id`, archived, again. `202 {"status":"queued"}` at once:
/// its outcome is always an event, `run_teardown_done` (nothing left on the
/// disk) or `run_archive_incomplete` (said again, with its last attempt, even
/// when the cause is the same). Idempotent: every step of a teardown skips
/// what is already done, and a Retry asked while one is in flight runs it
/// once more after it, never beside it. `409` on a Run not archived. The
/// Operation asked is the archive's (`cleanup_run`).
pub async fn retry_teardown(state: &Arc<Runs>, run_id: &str) -> Response {
    let (_, run_state) = match load_projected(state, run_id).await {
        Ok(found) => found,
        Err(resp) => return *resp,
    };
    if run_state.status != RunStatus::Archived {
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": "run is not archived: only the teardown of an archived run can be retried",
            })),
        )
            .into_response();
    }
    state.teardowns.mark_retried(run_id);
    state.queue_teardown(run_state);
    (
        StatusCode::ACCEPTED,
        Json(serde_json::json!({ "status": "queued" })),
    )
        .into_response()
}
