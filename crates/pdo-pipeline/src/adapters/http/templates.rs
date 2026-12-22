//! `POST /pipelines/{id}/templates` and `GET /pipelines/{id}/templates/{sha256}`:
//! the Modèles d'interface of a pipeline's nodes, kept by content. The upload
//! answers the `interface_template` field the node then carries; the editor
//! writes it into the draft, `pdo pipeline template set` into a version.

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use pdo_kernel::Actor;
use serde::Deserialize;

use super::{common_response, error, error_with_message};
use crate::application::{PipelineError, Pipelines};
use crate::domain::pipeline::MAX_TEMPLATE_BYTES;

/// The body limit of an upload: above the template limit, so a file a little
/// too large is refused with its reason rather than cut.
pub(super) const UPLOAD_BODY_LIMIT: usize = 4 * MAX_TEMPLATE_BYTES;

/// `?file=<name>`: the name the template was uploaded under.
#[derive(Debug, Deserialize)]
pub(super) struct UploadQuery {
    #[serde(default)]
    file: String,
}

/// **201** `{file, sha256, size}`; **422** `{error, message}` with the code
/// `template_not_html` or `template_too_large`, nothing written.
pub(super) async fn upload(
    State(pipelines): State<Arc<Pipelines>>,
    Extension(actor): Extension<Actor>,
    AxumPath(pipeline_id): AxumPath<String>,
    Query(query): Query<UploadQuery>,
    body: Bytes,
) -> Response {
    match pipelines.put_interface_template(&actor, &pipeline_id, &query.file, &body) {
        Ok(template) => (StatusCode::CREATED, Json(template)).into_response(),
        Err(e) => refusal(e),
    }
}

/// The template's bytes, as uploaded. Sent as a download, never rendered at
/// PDO's origin.
pub(super) async fn download(
    State(pipelines): State<Arc<Pipelines>>,
    Extension(actor): Extension<Actor>,
    AxumPath((pipeline_id, sha256)): AxumPath<(String, String)>,
) -> Response {
    match pipelines.interface_template(&actor, &pipeline_id, &sha256) {
        Ok(html) => (
            [
                (header::CONTENT_TYPE, "application/octet-stream"),
                (header::CONTENT_DISPOSITION, "attachment"),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            ],
            html,
        )
            .into_response(),
        Err(e) => refusal(e),
    }
}

fn refusal(e: PipelineError) -> Response {
    match e {
        PipelineError::Template(refusal) => error_with_message(
            StatusCode::UNPROCESSABLE_ENTITY,
            refusal.code().to_string(),
            refusal.message(),
        ),
        PipelineError::TemplateNotFound => error(
            StatusCode::NOT_FOUND,
            "the pipeline keeps no template of that SHA-256",
        ),
        PipelineError::BadRequest(message) => error(StatusCode::BAD_REQUEST, message),
        PipelineError::Storage(e) => error(StatusCode::INTERNAL_SERVER_ERROR, e),
        e => common_response(&e)
            .unwrap_or_else(|| error(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:?}"))),
    }
}
