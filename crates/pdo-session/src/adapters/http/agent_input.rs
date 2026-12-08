//! The agent's input of a node (CORE-488), the Brouillon of the Mode Chat
//! across the terminal:
//! - `POST /runs/{run_id}/nodes/{node_id}/input` — empty the agent's input,
//!   then type a text into it, no Enter;
//! - `POST /runs/{run_id}/nodes/{node_id}/input/take` — read what the agent's
//!   input holds, then empty it.
//!
//! Both through the Profil de saisie of the node's harness; refused for a
//! poste another poste's driving keeps out, and named when the harness has no
//! profile. Every refusal types nothing.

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
use crate::application::agent_input::{InputError, TakeInputCommand, WriteInputCommand};
use crate::application::terminal_text::TERMINAL_TEXT_MAX_BYTES;
use crate::domain::shared_terminal::sanitize_poste;
use crate::Session;

#[derive(Deserialize)]
pub(super) struct WriteInputRequest {
    #[serde(default)]
    iter: Option<i64>,
    #[serde(default)]
    text: String,
    /// The browser's poste (ADR-0075). Absent or malformed: a request from no
    /// poste.
    #[serde(default)]
    poste: Option<String>,
}

#[derive(Deserialize, Default)]
pub(super) struct TakeInputRequest {
    #[serde(default)]
    iter: Option<i64>,
    #[serde(default)]
    poste: Option<String>,
}

/// `200` once typed: the iteration whose session received the text.
#[derive(Serialize, TS)]
#[ts(export)]
pub struct WriteInputResponse {
    pub ok: bool,
    pub iter: i64,
}

/// `200` once read and emptied: what the agent's input held.
#[derive(Serialize, TS)]
#[ts(export)]
pub struct TakeInputResponse {
    pub ok: bool,
    pub iter: i64,
    /// The text, its line breaks as `\n`; empty when the input was.
    pub text: String,
}

/// `200 {ok, iter}` once typed; every refusal is named and types nothing.
pub(super) async fn write(
    State(session): State<Arc<Session>>,
    Extension(actor): Extension<Actor>,
    AxumPath((run_id, node_id)): AxumPath<(String, String)>,
    body: Result<Json<WriteInputRequest>, JsonRejection>,
) -> Response {
    let Json(body) = match body {
        Ok(body) => body,
        Err(rejection) => {
            return refusal(
                StatusCode::BAD_REQUEST,
                "bad_request",
                format!(
                    "expected a JSON body `{{\"text\": \"…\"}}` ({}); nothing typed",
                    rejection.body_text()
                ),
            )
        }
    };
    let command = WriteInputCommand {
        run_id: run_id.clone(),
        node_id: node_id.clone(),
        iter: body.iter,
        text: body.text,
        poste: sanitize_poste(body.poste.as_deref()),
    };
    match session.agent_input().write(&actor, command).await {
        Ok(iter) => (StatusCode::OK, Json(WriteInputResponse { ok: true, iter })).into_response(),
        Err(e) => refused(e, &run_id, &node_id),
    }
}

/// `200 {ok, iter, text}` once read and emptied; every refusal is named.
pub(super) async fn take(
    State(session): State<Arc<Session>>,
    Extension(actor): Extension<Actor>,
    AxumPath((run_id, node_id)): AxumPath<(String, String)>,
    body: Option<Json<TakeInputRequest>>,
) -> Response {
    let body = body.map(|Json(b)| b).unwrap_or_default();
    let command = TakeInputCommand {
        run_id: run_id.clone(),
        node_id: node_id.clone(),
        iter: body.iter,
        poste: sanitize_poste(body.poste.as_deref()),
    };
    match session.agent_input().take(&actor, command).await {
        Ok(taken) => (
            StatusCode::OK,
            Json(TakeInputResponse {
                ok: true,
                iter: taken.iter,
                text: taken.text,
            }),
        )
            .into_response(),
        Err(e) => refused(e, &run_id, &node_id),
    }
}

const NOTHING: &str = "nothing typed";

fn refused(error: InputError, run_id: &str, node_id: &str) -> Response {
    let slug = error.slug();
    match error {
        InputError::Refused(denied) => denied.into_response(),
        InputError::Session(wait, iter) => {
            let status = if wait.is_not_found() {
                StatusCode::NOT_FOUND
            } else {
                StatusCode::CONFLICT
            };
            let message = wait.gesture_message(run_id, node_id, iter);
            refusal(status, slug, format!("{message}; {NOTHING}"))
        }
        InputError::TooLong => refusal(
            StatusCode::BAD_REQUEST,
            slug,
            format!("text over {} KB; {NOTHING}", TERMINAL_TEXT_MAX_BYTES / 1024),
        ),
        InputError::NotPilot(pilot) => (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": slug,
                "recoverable": true,
                "message": format!(
                    "another poste has the terminal of {node_id}; {NOTHING}"
                ),
                "pilot": pilot.actor,
            })),
        )
            .into_response(),
        InputError::NoProfile => refusal(
            StatusCode::CONFLICT,
            slug,
            format!(
                "the harness of {node_id} declares no input profile: PDO cannot write or read its input; {NOTHING}"
            ),
        ),
        InputError::Unreadable => refusal(
            StatusCode::CONFLICT,
            slug,
            format!("the terminal of {node_id} shows no input box right now; {NOTHING}"),
        ),
        InputError::Failed(tmux_session) => refusal(
            StatusCode::BAD_GATEWAY,
            slug,
            format!("tmux refused a keystroke into {tmux_session}"),
        ),
    }
}
