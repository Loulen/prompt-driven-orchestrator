//! `POST /runs/{run_id}/nodes/{node_id}/native-question/answer` — a card of the
//! Mode Conversation answers the native question waiting in a node's session
//! (CORE-366): PDO types the keys that pick the options in its dialog.

use std::sync::Arc;

use axum::extract::rejection::JsonRejection;
use axum::extract::{Path as AxumPath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use pdo_harness::probes::QuestionAnswer;
use pdo_kernel::Actor;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::terminal_text::refusal;
use crate::application::answer_question::{AnswerQuestionCommand, AnswerQuestionError};
use crate::Session;

/// The answer to one question: the options picked (0-based, in the order the
/// question lists them) and the text of « Other ».
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct NativeAnswer {
    #[serde(default)]
    pub choices: Vec<usize>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other: Option<String>,
}

/// The body: one answer per question, in order.
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct NativeAnswerRequest {
    /// The iteration; the node's current one when absent.
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iter: Option<i64>,
    /// The transcript entry of the question answered: a card left on an
    /// older question is refused.
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<u32>,
    pub answers: Vec<NativeAnswer>,
}

/// `200` once the keys are typed: the dialog closes on them, and the hook after
/// the tool lifts the wait.
#[derive(Serialize, TS)]
#[ts(export)]
pub struct NativeAnswerResponse {
    pub ok: bool,
    pub iter: i64,
    /// The transcript entry of the question answered.
    pub index: u32,
}

const NOTHING: &str = "nothing typed";

pub(super) async fn answer(
    State(session): State<Arc<Session>>,
    Extension(actor): Extension<Actor>,
    AxumPath((run_id, node_id)): AxumPath<(String, String)>,
    body: Result<Json<NativeAnswerRequest>, JsonRejection>,
) -> Response {
    // Read after the Autorisation d'opération: a malformed body reaches the use
    // case with no answer, which it refuses once allowed.
    let (iter, index, answers, malformed) = match body {
        Ok(Json(body)) => (body.iter, body.index, body.answers, None),
        Err(rejection) => (None, None, Vec::new(), Some(rejection.body_text())),
    };
    let command = AnswerQuestionCommand {
        run_id: run_id.clone(),
        node_id: node_id.clone(),
        iter,
        index,
        answers: answers
            .into_iter()
            .map(|a| QuestionAnswer {
                choices: a.choices,
                other: a.other,
            })
            .collect(),
    };
    let error = match session.answer_question().execute(&actor, command).await {
        Ok(done) => {
            return (
                StatusCode::OK,
                Json(NativeAnswerResponse {
                    ok: true,
                    iter: done.iter,
                    index: done.index,
                }),
            )
                .into_response()
        }
        Err(error) => error,
    };
    let slug = error.slug();
    let (status, message) = match error {
        AnswerQuestionError::Refused(denied) => return denied.into_response(),
        AnswerQuestionError::Session(wait, iter) => (
            if wait.is_not_found() {
                StatusCode::NOT_FOUND
            } else {
                StatusCode::CONFLICT
            },
            wait.gesture_message(&run_id, &node_id, iter),
        ),
        AnswerQuestionError::NoNativeQuestion => (
            StatusCode::CONFLICT,
            format!("the harness of {node_id} asks no native question PDO can answer"),
        ),
        AnswerQuestionError::NoPendingQuestion => (
            StatusCode::CONFLICT,
            format!("no native question of {node_id} waits for an answer"),
        ),
        AnswerQuestionError::AlreadyAnswered => (
            StatusCode::CONFLICT,
            "this question already has its answer".to_string(),
        ),
        AnswerQuestionError::NotHeld => (
            StatusCode::CONFLICT,
            format!("the question of {node_id} waits in its terminal menu: answer it there"),
        ),
        AnswerQuestionError::Invalid(why) => match &malformed {
            Some(cause) => (
                StatusCode::BAD_REQUEST,
                format!("expected a JSON body `{{\"answers\": [{{\"choices\": […]}}]}}` ({cause})"),
            ),
            None => (StatusCode::BAD_REQUEST, why),
        },
        AnswerQuestionError::Unreadable(why) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("the transcript of {node_id} could not be read: {why}"),
        ),
        AnswerQuestionError::KeysFailed(tmux_session) => {
            return refusal(
                StatusCode::BAD_GATEWAY,
                slug,
                format!("tmux refused a key into {tmux_session}; the dialog may be half answered"),
            )
        }
    };
    let slug = if malformed.is_some() && slug == "invalid_answer" {
        "bad_request"
    } else {
        slug
    };
    refusal(status, slug, format!("{message}; {NOTHING}"))
}
