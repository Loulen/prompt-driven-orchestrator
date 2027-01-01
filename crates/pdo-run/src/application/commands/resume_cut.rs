//! « Resume » on a Run whose creation the last stop of the daemon cut.

use super::lifecycle::append_resumed;
use super::*;

/// Resume a Run whose creation the last stop cut (CORE-776): its creation is
/// finished first, the extensions told and its Affectation asked.
pub(super) async fn resume_cut_creation(state: &Arc<Runs>, run: &state::RunState) -> Response {
    if run.status == state::RunStatus::Paused {
        if let Err(failed) = append_resumed(state, &run.run_id).await {
            return *failed;
        }
    }
    state.finish_when_free(&run.run_id);
    let body = ReEvalSummary::default().into_response_body();
    (StatusCode::OK, Json(body)).into_response()
}
