//! `POST /runs/{run_id}/nodes/{node_id}/wait-user` — the declared wait (#588 /
//! ADR-0069): the agent says it is waiting on its user; and
//! `POST /sessions/{session_id}/wait-user`, the same from the agent of a
//! Session hébergée (ADR-0092), its `/lift` and `/turn-ended` included; and
//! `POST /runs/{run_id}/nodes/{node_id}/wait-user/lift`, the harness's hook once
//! the user answered its native question tool (CORE-349); and
//! `POST /runs/{run_id}/nodes/{node_id}/wait-user/turn-ended`, the harness's
//! turn end on an interactive node (CORE-364).

use std::sync::Arc;

use axum::extract::{Path as AxumPath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use pdo_kernel::Actor;
use serde::Deserialize;

use crate::application::declared_wait::{DeclareWaitCommand, DeclareWaitError};
use crate::application::hosted::HostedWaitError;
use crate::domain::declared_wait::{DeclareOutcome, WaitRefusal};
use crate::Session;

#[derive(Deserialize, Default)]
pub(super) struct WaitUserRequest {
    #[serde(default)]
    iter: Option<i64>,
    #[serde(default)]
    message: Option<String>,
    /// The proposed answers (CORE-367).
    #[serde(default)]
    options: Vec<String>,
    #[serde(default)]
    multi: bool,
}

/// Accepted on any node holding a live session; named `409` on a `script` node
/// or without a live session, `400` for `multi` with no option; `noop` on a
/// repeat with the same message and options.
pub(super) async fn declare(
    State(session): State<Arc<Session>>,
    Extension(actor): Extension<Actor>,
    AxumPath((run_id, node_id)): AxumPath<(String, String)>,
    body: Option<Json<WaitUserRequest>>,
) -> Response {
    let Json(body) = body.unwrap_or_default();
    let iter = body.iter.unwrap_or(1);
    let command = DeclareWaitCommand {
        run_id: run_id.clone(),
        node_id: node_id.clone(),
        iter,
        message: body.message,
        options: body.options,
        multi: body.multi,
    };
    match session.declare_wait().execute(&actor, command).await {
        Ok(outcome) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "ok": true,
                "awaiting": true,
                "noop": outcome == DeclareOutcome::Noop,
                "refreshed": outcome == DeclareOutcome::Refreshed,
            })),
        )
            .into_response(),
        Err(DeclareWaitError::Refused(denied)) => denied.into_response(),
        Err(DeclareWaitError::Wait(refusal)) => wait_refused(&refusal, &run_id, &node_id, iter),
    }
}

/// The body of `wait-user/lift` and `wait-user/turn-ended`.
#[derive(Deserialize, Default)]
pub(super) struct LiftRequest {
    #[serde(default)]
    iter: Option<i64>,
}

/// `POST /runs/{run_id}/nodes/{node_id}/wait-user/lift` — the harness's hook
/// after its native question tool (CORE-349): lifts a `declared` wait only;
/// `lifted: false` for anything else, never a refusal by state.
pub(super) async fn lift(
    State(session): State<Arc<Session>>,
    Extension(actor): Extension<Actor>,
    AxumPath((run_id, node_id)): AxumPath<(String, String)>,
    body: Option<Json<LiftRequest>>,
) -> Response {
    let Json(body) = body.unwrap_or_default();
    let iter = body.iter.unwrap_or(1);
    match session
        .lift_on_answer()
        .execute(&actor, &run_id, &node_id, iter)
        .await
    {
        Ok(lifted) => (
            StatusCode::OK,
            Json(serde_json::json!({ "ok": true, "lifted": lifted })),
        )
            .into_response(),
        Err(DeclareWaitError::Refused(denied)) => denied.into_response(),
        Err(DeclareWaitError::Wait(refusal)) => wait_refused(&refusal, &run_id, &node_id, iter),
    }
}

/// `POST /runs/{run_id}/nodes/{node_id}/wait-user/turn-ended` — the harness's
/// turn end (CORE-364): declares the `turn_ended` wait of an interactive node;
/// `declared: false` on a node that is not interactive or already waits (a
/// `turn_ended` wait is refreshed, CORE-495).
pub(super) async fn turn_ended(
    State(session): State<Arc<Session>>,
    Extension(actor): Extension<Actor>,
    AxumPath((run_id, node_id)): AxumPath<(String, String)>,
    body: Option<Json<LiftRequest>>,
) -> Response {
    let Json(body) = body.unwrap_or_default();
    let iter = body.iter.unwrap_or(1);
    match session
        .declare_wait()
        .on_turn_end(&actor, &run_id, &node_id, iter)
        .await
    {
        Ok(outcome) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "ok": true,
                "declared": outcome == DeclareOutcome::Declared,
            })),
        )
            .into_response(),
        Err(DeclareWaitError::Refused(denied)) => denied.into_response(),
        Err(DeclareWaitError::Wait(refusal)) => wait_refused(&refusal, &run_id, &node_id, iter),
    }
}

/// The body of a hosted session's `wait-user`.
#[derive(Deserialize, Default)]
pub(super) struct HostedWaitRequest {
    #[serde(default)]
    message: Option<String>,
}

/// Accepted on a Session hébergée whose agent runs; named `404` for a name
/// not recorded, `409` for a session not running; `noop` on a repeat with
/// the same message.
pub(super) async fn declare_hosted(
    State(session): State<Arc<Session>>,
    Extension(actor): Extension<Actor>,
    AxumPath(session_id): AxumPath<String>,
    body: Option<Json<HostedWaitRequest>>,
) -> Response {
    let Json(body) = body.unwrap_or_default();
    let message = body.message.as_deref();
    match session
        .hosted()
        .declare_wait(&actor, &session_id, message)
        .await
    {
        Ok(outcome) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "ok": true,
                "awaiting": true,
                "noop": outcome == DeclareOutcome::Noop,
                "refreshed": outcome == DeclareOutcome::Refreshed,
            })),
        )
            .into_response(),
        Err(refusal) => hosted_wait_refused(refusal, &session_id),
    }
}

/// `POST /sessions/{session_id}/wait-user/lift`: the harness's hook after its
/// native question tool, in a Session hébergée; lifts the wait that question
/// declared only, `lifted: false` for anything else.
pub(super) async fn lift_hosted(
    State(session): State<Arc<Session>>,
    Extension(actor): Extension<Actor>,
    AxumPath(session_id): AxumPath<String>,
) -> Response {
    match session.hosted().lift_on_answer(&actor, &session_id).await {
        Ok(lifted) => (
            StatusCode::OK,
            Json(serde_json::json!({ "ok": true, "lifted": lifted })),
        )
            .into_response(),
        Err(refusal) => hosted_wait_refused(refusal, &session_id),
    }
}

/// `POST /sessions/{session_id}/wait-user/turn-ended`: the harness's turn end
/// in a Session hébergée, which then waits for a person; `declared: false`
/// for one that already waits, or whose agent has background work open.
pub(super) async fn hosted_turn_ended(
    State(session): State<Arc<Session>>,
    Extension(actor): Extension<Actor>,
    AxumPath(session_id): AxumPath<String>,
) -> Response {
    match session.hosted().turn_ended(&actor, &session_id).await {
        Ok(outcome) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "ok": true,
                "declared": outcome == DeclareOutcome::Declared,
            })),
        )
            .into_response(),
        Err(refusal) => hosted_wait_refused(refusal, &session_id),
    }
}

fn hosted_wait_refused(refusal: HostedWaitError, session_id: &str) -> Response {
    let status = match refusal {
        HostedWaitError::Refused(denied) => return denied.into_response(),
        HostedWaitError::NotFound => StatusCode::NOT_FOUND,
        HostedWaitError::NotRunning => StatusCode::CONFLICT,
    };
    (
        status,
        Json(serde_json::json!({
            "error": refusal.slug(),
            "recoverable": true,
            "message": refusal.message(session_id),
        })),
    )
        .into_response()
}

/// Every refusal is named; the CLI maps them to exit 3 (refused, still your
/// turn — nothing terminal happened).
fn wait_refused(refusal: &WaitRefusal, run_id: &str, node_id: &str, iter: i64) -> Response {
    let status = if refusal.is_not_found() {
        StatusCode::NOT_FOUND
    } else if refusal.is_bad_request() {
        StatusCode::BAD_REQUEST
    } else {
        StatusCode::CONFLICT
    };
    (
        status,
        Json(serde_json::json!({
            "error": refusal.slug(),
            "recoverable": true,
            "message": refusal.message(run_id, node_id, iter),
        })),
    )
        .into_response()
}
