//! A creation answered as `POST /runs` answers it: `201`, the new id, and
//! where the Run stands (its place in the queue, its preparation).

use std::sync::Arc;

use axum::extract::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

use super::request::{CreateRunRequest, CreateRunResponse, InputFile};
use crate::application::session_claim::SessionClaim;
use crate::Runs;

impl Runs {
    /// [`Self::start_run`], answered as `POST /runs` answers it: `201` and the
    /// new id, or the refusal's status and body.
    pub(crate) async fn create_run_response(
        self: &Arc<Self>,
        req: CreateRunRequest,
        attachments: Vec<InputFile>,
        session: Option<SessionClaim>,
    ) -> Response {
        match self.start_run(req, attachments, session).await {
            Ok(run_id) => {
                let (queue_rank, preparation) = self.created_standing(&run_id).await;
                let created = CreateRunResponse {
                    run_id,
                    queue_rank,
                    preparation,
                };
                (StatusCode::CREATED, Json(created)).into_response()
            }
            Err((status, body)) => (status, Json(body)).into_response(),
        }
    }
}
