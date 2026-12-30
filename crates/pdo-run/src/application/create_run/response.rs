//! A creation answered as `POST /runs` answers it: `201`, the new id, and
//! where the Run stands (its place in the queue and why it waits, its
//! preparation).

use std::sync::Arc;

use axum::extract::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

use pdo_extension_api::WaitReason;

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
        // Who asked reads why it waits, in their own words.
        let reader = req.created_by.clone();
        match self.start_run(req, attachments, session).await {
            Ok(run_id) => {
                let (queue_rank, preparation) = self.created_standing(&run_id).await;
                let said =
                    queue_rank.and_then(|_| self.runners().wait_reason(&run_id, reader.as_ref()));
                let waiting = match said {
                    None if queue_rank.is_some() => self.floor_wait_reason(&run_id).await,
                    said => said,
                };
                let waiting = match waiting {
                    Some(why) => Some(self.with_absolute_link(why).await),
                    None => None,
                };
                let created = CreateRunResponse {
                    run_id,
                    queue_rank,
                    waiting,
                    preparation,
                };
                (StatusCode::CREATED, Json(created)).into_response()
            }
            Err((status, body)) => (status, Json(body)).into_response(),
        }
    }
}

impl Runs {
    /// `why` with its link under the Public URL when it is a link of the
    /// interface (`#/…`, `/…`): the person may read it outside the browser.
    async fn with_absolute_link(&self, mut why: WaitReason) -> WaitReason {
        if let Some(link) = why.link.as_deref().filter(|l| l.starts_with(['#', '/'])) {
            let url = crate::application::settings::public_url(self).await;
            why.link = Some(format!("{url}/{}", link.trim_start_matches('/')));
        }
        why
    }
}
