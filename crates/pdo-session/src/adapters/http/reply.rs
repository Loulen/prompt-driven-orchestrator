//! `POST /runs/{run_id}/nodes/{node_id}/reply` — the **Réponse** (CORE-365): a
//! message typed (or pasted) and submitted into a node's live session,
//! spectator included, taking no control; `409 harness_dialog_on_screen`
//! while a dialog of the harness holds its screen (CORE-630). The body may name the poste it comes from: the
//! answer then says whether another poste keeps the terminal.

use std::sync::Arc;

use axum::extract::rejection::JsonRejection;
use axum::extract::{Path as AxumPath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use pdo_kernel::Actor;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::terminal_text::refusal;
use crate::application::reply::{ReplyCommand, ReplyError, REPLY_MAX_BYTES};
use crate::domain::set_aside::SetAsideResume;
use crate::domain::shared_terminal::sanitize_poste;
use crate::Session;

#[derive(Deserialize)]
pub(super) struct ReplyRequest {
    #[serde(default)]
    iter: Option<i64>,
    text: String,
    /// The browser's poste (ADR-0075). Absent or malformed: a request from no
    /// poste.
    #[serde(default)]
    poste: Option<String>,
}

/// `200` once submitted.
#[derive(Serialize, TS)]
#[ts(export)]
pub struct ReplyResponse {
    pub ok: bool,
    /// The iteration whose session received the Réponse.
    pub iter: i64,
    /// It lifted the wait the node showed.
    pub resumed: bool,
    /// Another poste has the hand on the terminal, and keeps it.
    pub pilot_elsewhere: bool,
    /// The node waited set aside (ADR-0133): the Réponse is kept, and the
    /// Reprise of its Run it asked for stands here.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub set_aside: Option<SetAsideResume>,
}

const NOTHING: &str = "nothing sent";

/// The reason of the refusal while a dialog of the harness holds the screen
/// (CORE-630): a page reads it to offer the terminal.
pub const HARNESS_DIALOG: &str = "harness_dialog_on_screen";

/// `200 {ok, iter, resumed, pilot_elsewhere}` once submitted; every refusal is
/// named and sends nothing.
pub(super) async fn send(
    State(session): State<Arc<Session>>,
    Extension(actor): Extension<Actor>,
    AxumPath((run_id, node_id)): AxumPath<(String, String)>,
    body: Result<Json<ReplyRequest>, JsonRejection>,
) -> Response {
    // The body is read after the Autorisation d'opération: a malformed body
    // reaches the use case as an empty text, which it refuses once allowed.
    let (iter, text, poste, malformed) = match body {
        Ok(Json(body)) => (body.iter, body.text, body.poste, None),
        Err(rejection) => (None, String::new(), None, Some(rejection.body_text())),
    };
    let command = ReplyCommand {
        run_id: run_id.clone(),
        node_id: node_id.clone(),
        iter,
        text,
        poste: sanitize_poste(poste.as_deref()),
    };
    match session.reply().execute(&actor, command).await {
        Ok(replied) => (
            StatusCode::OK,
            Json(ReplyResponse {
                ok: true,
                iter: replied.iter,
                resumed: replied.resumed,
                pilot_elsewhere: replied.pilot_elsewhere,
                set_aside: replied.set_aside,
            }),
        )
            .into_response(),
        Err(ReplyError::Refused(denied)) => denied.into_response(),
        Err(ReplyError::Empty) => match malformed {
            Some(cause) => refusal(
                StatusCode::BAD_REQUEST,
                "bad_request",
                format!("expected a JSON body `{{\"text\": \"…\"}}` ({cause}); {NOTHING}"),
            ),
            None => refusal(
                StatusCode::BAD_REQUEST,
                "empty_text",
                format!("empty reply; {NOTHING}"),
            ),
        },
        Err(ReplyError::TooLong) => refusal(
            StatusCode::BAD_REQUEST,
            "text_too_long",
            format!("reply over {} KB; {NOTHING}", REPLY_MAX_BYTES / 1024),
        ),
        Err(ReplyError::Session(wait, iter)) => {
            let status = if wait.is_not_found() {
                StatusCode::NOT_FOUND
            } else {
                StatusCode::CONFLICT
            };
            let message = wait.gesture_message(&run_id, &node_id, iter);
            refusal(status, wait.slug(), format!("{message}; {NOTHING}"))
        }
        Err(ReplyError::Failed(tmux_session)) => refusal(
            StatusCode::BAD_GATEWAY,
            "paste_failed",
            format!("tmux refused the reply into {tmux_session}; {NOTHING}"),
        ),
        Err(ReplyError::HarnessDialog) => refusal(
            StatusCode::CONFLICT,
            HARNESS_DIALOG,
            format!(
                "the agent's terminal shows a dialog (a permission request, a menu): answer it \
                 in the terminal, then send again; {NOTHING}"
            ),
        ),
        Err(ReplyError::NotKept(why)) => refusal(
            StatusCode::INTERNAL_SERVER_ERROR,
            "not_kept",
            format!("the node is set aside and its answer was not kept ({why}); {NOTHING}"),
        ),
    }
}
