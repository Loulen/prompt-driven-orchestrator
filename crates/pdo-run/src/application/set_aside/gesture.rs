//! « Resume » on a Run set aside (ADR-0133): `resume_run`, `pdo run resume`.

use std::sync::Arc;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

use super::resume::ResumeCause;
use crate::application::events::emit_run_event;
use crate::domain::event::EventKind;
use crate::Runs;

impl Runs {
    /// Its Reprise asked (a Run also paused is unpaused first), where it
    /// stands answered (`resuming` on a Runner, `waiting` for one); `409`
    /// with why when it was refused.
    pub(crate) async fn resume_gesture(self: &Arc<Self>, run_id: &str, paused: bool) -> Response {
        if paused {
            emit_run_event(self, run_id, EventKind::RunResumed, None).await;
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
            Ok(resumption) => (
                StatusCode::OK,
                Json(serde_json::json!({ "ok": true, "set_aside": resumption })),
            )
                .into_response(),
            Err(e) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": format!("error: {e}") })),
            )
                .into_response(),
        }
    }
}
