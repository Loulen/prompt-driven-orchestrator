//! `POST /runs/{run_id}/set-aside` (ADR-0133): a person sets a Run aside, its
//! sessions stopped, its place on its provided Runner given back. Its
//! Reprise: an answer to one of its nodes, `resume_run`, a message to its
//! Pipeline Manager.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Json, Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Extension;
use pdo_extension_api::{SetAsideRequest, SET_ASIDE_FAILED, SET_ASIDE_RUN_NOT_FOUND};
use pdo_kernel::Actor;
use serde::Deserialize;

use crate::application::gesture;
use crate::application::operations::on_run;
use crate::Runs;

/// The body of `POST /runs/{run_id}/set-aside`, every field optional.
#[derive(Debug, Default, Deserialize)]
pub(super) struct SetAsideBody {
    /// How long a node at work may take to end its turn, in seconds.
    #[serde(default)]
    turn_delay_secs: Option<u64>,
}

pub(super) async fn set_aside(
    State(runs): State<Arc<Runs>>,
    Extension(actor): Extension<Actor>,
    Path(run_id): Path<String>,
    body: Option<Json<SetAsideBody>>,
) -> Response {
    if let Err(denied) = runs.authorize(&actor, &on_run("set_aside", &run_id)).await {
        return denied.into_response();
    }
    let body = body.map(|Json(b)| b).unwrap_or_default();
    let request = SetAsideRequest::new(&run_id)
        .with_turn_delay(body.turn_delay_secs.map(Duration::from_secs));
    match gesture::by(&actor, &run_id, runs.set_aside(&request)).await {
        Ok(done) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "ok": true,
                "nodes": done.nodes,
                "runner_name": done.runner_name,
            })),
        )
            .into_response(),
        Err(refusal) => {
            let status = match refusal.code.as_str() {
                SET_ASIDE_FAILED => StatusCode::INTERNAL_SERVER_ERROR,
                SET_ASIDE_RUN_NOT_FOUND => StatusCode::NOT_FOUND,
                _ => StatusCode::CONFLICT,
            };
            (
                status,
                Json(serde_json::json!({
                    "error": refusal.code,
                    "message": refusal.reason,
                    "node_id": refusal.node_id,
                })),
            )
                .into_response()
        }
    }
}
