//! A gesture on the Agent de support that was not made: its status, its code and
//! its sentence.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

use super::views::SupportRefusalView;
use crate::application::support::{ChoiceRefusal, SupportError};
use crate::domain::support_sources::CoreSourceRefusal;

/// A gesture not made, as a JSON body `{error, message}`: `error` names the
/// case for a client, `message` says it to a person.
pub(super) fn refused(e: SupportError) -> Response {
    let (status, error, message) = match e {
        SupportError::Refused(denied) => return denied.into_response(),
        SupportError::Choice(refusal) => {
            let status = match refusal {
                ChoiceRefusal::NotInstalled(_) => StatusCode::CONFLICT,
                ChoiceRefusal::Unreadable(_) => StatusCode::SERVICE_UNAVAILABLE,
                _ => StatusCode::BAD_REQUEST,
            };
            (status, choice_code(&refusal), refusal.to_string())
        }
        SupportError::Nowhere { harness, refusal } => {
            let message = match &refusal.remedy {
                Some(remedy) => format!("{}. {remedy}", refusal.reason.trim_end_matches('.')),
                None => refusal.reason.clone(),
            };
            let body = serde_json::json!({
                "error": "support_agent_refused",
                "message": message,
                "refusal": SupportRefusalView {
                    code: refusal.code,
                    harness: Some(harness),
                    reason: refusal.reason,
                    remedy: refusal.remedy,
                },
            });
            return (StatusCode::CONFLICT, Json(body)).into_response();
        }
        SupportError::AlreadyOpen(agent) => (
            StatusCode::CONFLICT,
            "support_agent_open",
            match agent {
                Some(agent) => format!(
                    "a support agent is open ({}): ask it, or close it to open another",
                    agent.harness
                ),
                None => "a support agent is open: ask it, or close it to open another".into(),
            },
        ),
        SupportError::NotOpen => (
            StatusCode::NOT_FOUND,
            "no_support_agent",
            "no support agent is open: open one first".into(),
        ),
        SupportError::Preparing => (
            StatusCode::CONFLICT,
            "support_agent_preparing",
            "your support agent is still being prepared on its Runner: ask again in a moment"
                .into(),
        ),
        SupportError::NotResumed(why) => (
            StatusCode::CONFLICT,
            "support_agent_not_resumed",
            format!("your support agent is set aside and did not resume: {why}"),
        ),
        SupportError::NotReading => (
            StatusCode::CONFLICT,
            "support_agent_not_reading",
            "your support agent does not read questions now, and yours was not sent: it is still \
             starting, or its terminal waits for an answer. Look at its terminal, then ask again"
                .into(),
        ),
        SupportError::NotDelivered => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "question_not_delivered",
            "the question did not reach the support agent: try again".into(),
        ),
        SupportError::EmptyQuestion => (
            StatusCode::BAD_REQUEST,
            "empty_question",
            "the question is empty".into(),
        ),
        SupportError::CoreSource(refusal) => {
            let (status, error) = match refusal {
                CoreSourceRefusal::NoPublicTag { .. } => (StatusCode::CONFLICT, "no_public_tag"),
                CoreSourceRefusal::Unchecked { .. } => {
                    (StatusCode::SERVICE_UNAVAILABLE, "core_source_unchecked")
                }
                CoreSourceRefusal::CloneFailed { .. } => {
                    (StatusCode::BAD_GATEWAY, "core_source_clone_failed")
                }
            };
            (status, error, refusal.to_string())
        }
        SupportError::Failed(message) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "support_agent_failed",
            message,
        ),
    };
    (
        status,
        Json(serde_json::json!({ "error": error, "message": message })),
    )
        .into_response()
}

pub(super) fn choice_code(refusal: &ChoiceRefusal) -> &'static str {
    match refusal {
        ChoiceRefusal::Inherit => "agent_required",
        ChoiceRefusal::UnknownProfile(_) => "unknown_profile",
        ChoiceRefusal::UnknownHarness(_) => "unknown_harness",
        ChoiceRefusal::NotInstalled(_) => "harness_not_installed",
        ChoiceRefusal::Unreadable(_) => "profiles_unreadable",
    }
}
