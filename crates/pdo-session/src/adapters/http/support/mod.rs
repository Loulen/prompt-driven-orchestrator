//! `/sessions/support*`: the Agent de support of the caller, one per Actor.

mod refused;
mod views;

use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use pdo_kernel::Actor;

use self::refused::{choice_code, refused};
pub use self::views::{
    AskSupportRequest, CheckSupportRequest, CheckSupportResponse, CoreSourceRequest,
    CoreSourceResponse, OpenSupportRequest, StillThereView, SupportAgentView, SupportAsideView,
    SupportPhaseView, SupportRefusalView, SupportStatusResponse,
};
use crate::application::support::{ChoiceRefusal, CoreSourceAt, SupportError, SupportPlace};
use crate::Session;

pub(super) async fn status(
    State(session): State<Arc<Session>>,
    Extension(actor): Extension<Actor>,
) -> Response {
    Json(SupportStatusResponse::from(
        session.support().status(&actor).await,
    ))
    .into_response()
}

pub(super) async fn open(
    State(session): State<Arc<Session>>,
    Extension(actor): Extension<Actor>,
    Json(req): Json<OpenSupportRequest>,
) -> Response {
    let support = session.support();
    match support
        .open(
            &actor,
            &req.choice,
            req.question.as_deref(),
            req.replace.unwrap_or(false),
        )
        .await
    {
        Ok(_) => (
            StatusCode::CREATED,
            Json(SupportStatusResponse::from(support.status(&actor).await)),
        )
            .into_response(),
        Err(e) => refused(e),
    }
}

/// `POST /sessions/support/check`: nothing is opened; a refusal is an answer
/// (`200`), which the interface shows before a question is written.
pub(super) async fn check(
    State(session): State<Arc<Session>>,
    Extension(actor): Extension<Actor>,
    Json(req): Json<CheckSupportRequest>,
) -> Response {
    let (runner, refusal) = match session.support().would_open(&actor, &req.choice).await {
        Ok(SupportPlace::On(name)) => (Some(name), None),
        Ok(SupportPlace::Here) => (None, None),
        Err(SupportError::Nowhere { harness, refusal }) => {
            let refusal = SupportRefusalView {
                code: refusal.code,
                harness: Some(harness),
                reason: refusal.reason,
                remedy: refusal.remedy,
            };
            (None, Some(refusal))
        }
        Err(SupportError::Choice(refusal)) => {
            let refusal = SupportRefusalView {
                code: choice_code(&refusal).into(),
                harness: match &refusal {
                    ChoiceRefusal::NotInstalled(name) => Some(name.clone()),
                    _ => None,
                },
                reason: refusal.to_string(),
                remedy: None,
            };
            (None, Some(refusal))
        }
        Err(e) => return refused(e),
    };
    Json(CheckSupportResponse { runner, refusal }).into_response()
}

/// `POST /sessions/support/resume`: the caller's agent, set aside, resumes
/// without a question.
pub(super) async fn resume(
    State(session): State<Arc<Session>>,
    Extension(actor): Extension<Actor>,
) -> Response {
    let support = session.support();
    match support.resume(&actor).await {
        Ok(_) => Json(SupportStatusResponse::from(support.status(&actor).await)).into_response(),
        Err(e) => refused(e),
    }
}

pub(super) async fn ask(
    State(session): State<Arc<Session>>,
    Extension(actor): Extension<Actor>,
    Json(req): Json<AskSupportRequest>,
) -> Response {
    let support = session.support();
    match support.ask(&actor, &req.question).await {
        Ok(_) => Json(SupportStatusResponse::from(support.status(&actor).await)).into_response(),
        Err(e) => refused(e),
    }
}

/// `POST /sessions/support/keep`: « Keep », the caller's agent stays.
pub(super) async fn keep(
    State(session): State<Arc<Session>>,
    Extension(actor): Extension<Actor>,
) -> Response {
    let support = session.support();
    match support.keep(&actor) {
        Ok(_) => Json(SupportStatusResponse::from(support.status(&actor).await)).into_response(),
        Err(e) => refused(e),
    }
}

/// `POST /sessions/support/source`: the core's code at the instance's tag.
pub(super) async fn source(
    State(session): State<Arc<Session>>,
    Extension(actor): Extension<Actor>,
    body: axum::body::Bytes,
) -> Response {
    let request: CoreSourceRequest = serde_json::from_slice(&body).unwrap_or_default();
    let (tag, path, repository) = match session.support().core_source(&actor).await {
        Ok(CoreSourceAt::Here(checkout)) => {
            (checkout.tag, Some(checkout.dir.display().to_string()), None)
        }
        Ok(CoreSourceAt::Elsewhere { tag, repository }) if request.clones => {
            (tag, None, Some(repository))
        }
        Ok(CoreSourceAt::Elsewhere { .. }) => {
            let message = "the core's code is cloned on the machine of the support agent: update \
                           the pdo of its Runner";
            let body = serde_json::json!({ "error": "core_source_elsewhere", "message": message });
            return (StatusCode::CONFLICT, Json(body)).into_response();
        }
        Err(e) => return refused(e),
    };
    Json(CoreSourceResponse {
        tag,
        path,
        repository,
    })
    .into_response()
}

pub(super) async fn close(
    State(session): State<Arc<Session>>,
    Extension(actor): Extension<Actor>,
) -> Response {
    let support = session.support();
    match support.close(&actor).await {
        Ok(_) => Json(SupportStatusResponse::from(support.status(&actor).await)).into_response(),
        Err(e) => refused(e),
    }
}
