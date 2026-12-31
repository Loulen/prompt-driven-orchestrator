//! « Resume » on a Run set aside (ADR-0133): `resume_run`, `pdo run resume`.

use std::sync::Arc;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

use super::resume::ResumeCause;
use crate::application::events::{emit_run_event, load_projected};
use crate::application::scheduler::run_end::end_if_asked;
use crate::domain::event::EventKind;
use crate::Runs;

impl Runs {
    /// Its Reprise asked (a Run also paused is unpaused first), where it
    /// stands answered (`resuming` on a Runner, `waiting` for one); `409`
    /// with why when it was refused. A Run one of its nodes ended during the
    /// pause ends here: no Runner is asked for it.
    pub(crate) async fn resume_gesture(self: &Arc<Self>, run_id: &str, paused: bool) -> Response {
        if paused {
            emit_run_event(self, run_id, EventKind::RunResumed, None).await;
            if let Some(end) = end_if_asked(self, run_id).await {
                let body = serde_json::json!({ "ok": true, "reason": end.to_string() });
                return self.answer_with_run_status(run_id, body).await;
            }
        }
        match Box::pin(self.ask_resume(run_id, ResumeCause::Resume)).await {
            Ok(Some(resumption)) if resumption.refusal.is_some() => (
                StatusCode::CONFLICT,
                Json(serde_json::json!({
                    "error": "resume_refused",
                    "message": resumption.refusal,
                })),
            )
                .into_response(),
            Ok(resumption) => {
                let body = serde_json::json!({ "ok": true, "set_aside": resumption });
                self.answer_with_run_status(run_id, body).await
            }
            Err(e) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": format!("error: {e}") })),
            )
                .into_response(),
        }
    }

    /// `body`, with the state of the Run as the command left it (ADR-0025).
    async fn answer_with_run_status(&self, run_id: &str, mut body: serde_json::Value) -> Response {
        match load_projected(self, run_id).await {
            Ok((_, run)) => {
                body["run_status"] = serde_json::json!(run.status);
                (StatusCode::OK, Json(body)).into_response()
            }
            Err(refusal) => *refusal,
        }
    }
}
