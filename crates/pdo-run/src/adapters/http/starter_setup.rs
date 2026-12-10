//! `POST /starter-pipelines/setup` (CORE-521): the Run d'initialisation of a
//! Projet, on an optional source branch. `pdo starter-pipelines setup` calls
//! it.

use std::sync::Arc;

use axum::extract::rejection::JsonRejection;
use axum::extract::{Json, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Extension;
use pdo_kernel::Actor;

use crate::application::starter_setup::StarterSetupRequest;
use crate::Runs;

pub(super) async fn setup(
    State(runs): State<Arc<Runs>>,
    Extension(actor): Extension<Actor>,
    body: Result<Json<StarterSetupRequest>, JsonRejection>,
) -> Response {
    match body {
        Ok(Json(asked)) => runs.set_up_starter_pipelines(&actor, asked).await,
        Err(rejection) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": rejection.body_text() })),
        )
            .into_response(),
    }
}
