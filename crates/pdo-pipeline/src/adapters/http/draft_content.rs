//! `GET | PUT /pipelines/{id}/draft/content`: the shared draft of a pipeline
//! (ADR-0088) read and written in one request, for a command line
//! (`pdo pipeline draft show | save`) rather than a canvas's socket.

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{Path as AxumPath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use pdo_kernel::Actor;
use serde::Deserialize;

use super::{common_response, error, error_with_message, structured_parse_error};
use crate::application::{PipelineError, Pipelines};

/// `PUT /pipelines/{id}/draft/content`: the whole YAML, and the prompts to
/// change (a node left out keeps its prompt).
#[derive(Debug, Deserialize)]
pub(super) struct DraftWriteRequest {
    yaml: String,
    #[serde(default)]
    prompts: HashMap<String, String>,
}

/// `{id, yaml, prompts}`: the draft as it stands.
pub(super) async fn read(
    State(pipelines): State<Arc<Pipelines>>,
    Extension(actor): Extension<Actor>,
    AxumPath(pipeline_id): AxumPath<String>,
) -> Response {
    match pipelines.read_draft(&actor, &pipeline_id).await {
        Ok(draft) => Json(serde_json::json!({
            "id": pipeline_id,
            "yaml": draft.yaml,
            "prompts": draft.prompts,
        }))
        .into_response(),
        Err(e) => refusal(e),
    }
}

/// `{ok, id, fields, diagnostics}`: the fields the write changed, empty when
/// the draft held all of it already, and the warnings of the YAML written.
pub(super) async fn write(
    State(pipelines): State<Arc<Pipelines>>,
    Extension(actor): Extension<Actor>,
    AxumPath(pipeline_id): AxumPath<String>,
    Json(req): Json<DraftWriteRequest>,
) -> Response {
    match pipelines
        .write_draft(&actor, &pipeline_id, &req.yaml, &req.prompts)
        .await
    {
        Ok(written) => Json(serde_json::json!({
            "ok": true,
            "id": pipeline_id,
            "fields": written.fields,
            "diagnostics": written.diagnostics,
        }))
        .into_response(),
        Err(e) => refusal(e),
    }
}

fn refusal(e: PipelineError) -> Response {
    match e {
        PipelineError::Invalid(e) => structured_parse_error("invalid YAML", &e),
        PipelineError::BadRequest(e) => error(StatusCode::BAD_REQUEST, e),
        PipelineError::NoDraft => {
            let message = "the pipeline's file does not parse, so it has no draft: \
                           save a version that parses with `pdo pipeline save`"
                .to_string();
            error_with_message(StatusCode::CONFLICT, message.clone(), message)
        }
        e => common_response(&e)
            .unwrap_or_else(|| error(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:?}"))),
    }
}
