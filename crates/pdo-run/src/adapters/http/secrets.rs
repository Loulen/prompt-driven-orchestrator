//! `/runs/{run_id}/secrets`: the Secrets confiés of a Run (CONTEXT.md).
//! `PUT /runs/{run_id}/secrets/{name}` gives one, its value in the body and
//! nowhere else; `GET /runs/{run_id}/secrets` lists their names. A node asks for
//! one with `POST /runs/{run_id}/nodes/{node_id}/secret-requests`, refused with
//! `POST …/secret-requests/{name}/refuse`. No route answers a value.

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Json, Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Extension;
use pdo_kernel::Actor;
use serde::Deserialize;

use crate::application::run_secrets::request::{RequestRefusal, Requested};
use crate::application::run_secrets::SecretRefusal;
use crate::Runs;

/// The body of `PUT /runs/{run_id}/secrets/{name}`.
#[derive(Deserialize)]
struct GivenValue {
    value: String,
}

/// The body is read by hand: what a refused body holds may be the secret, and
/// the usual refusal quotes it.
pub(super) async fn give(
    State(runs): State<Arc<Runs>>,
    Extension(actor): Extension<Actor>,
    Path((run_id, name)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    let value = serde_json::from_slice::<GivenValue>(&body).map(|body| body.value);
    // Refused by the use case, once it knows the caller may give one.
    let given = runs
        .give_secret(&actor, &run_id, &name, value.as_deref().unwrap_or_default())
        .await;
    match given {
        Ok(()) => Json(serde_json::json!({ "ok": true, "name": name })).into_response(),
        Err(SecretRefusal::Denied(denied)) => denied.into_response(),
        Err(SecretRefusal::Unread(answer)) => *answer,
        Err(SecretRefusal::Invalid(_)) if value.is_err() => refused(
            StatusCode::BAD_REQUEST,
            "invalid_body",
            "the body must be a JSON object with the secret in `value`, a string",
        ),
        Err(SecretRefusal::Invalid(why)) => {
            refused(StatusCode::BAD_REQUEST, "invalid_secret", &why)
        }
        Err(SecretRefusal::Ended) => refused(
            StatusCode::CONFLICT,
            "run_ended",
            "the Run has ended: its secrets are erased and it takes none. Reopen it first",
        ),
        Err(SecretRefusal::NotKept(why)) => refused(
            StatusCode::BAD_GATEWAY,
            "secret_not_kept",
            &format!("the secret did not reach the nodes of the Run: {why}. Give it again"),
        ),
    }
}

pub(super) async fn list(State(runs): State<Arc<Runs>>, Path(run_id): Path<String>) -> Response {
    match runs.list_secrets(&run_id).await {
        Ok(list) => Json(list).into_response(),
        Err(answer) => *answer,
    }
}

/// The body of `POST …/secret-requests`.
#[derive(Deserialize)]
pub(super) struct RequestBody {
    name: String,
    /// The node's current iteration when absent.
    #[serde(default)]
    iter: Option<i64>,
}

/// `given`: the Run has the secret, the node does not wait.
pub(super) async fn request(
    State(runs): State<Arc<Runs>>,
    Extension(actor): Extension<Actor>,
    Path((run_id, node_id)): Path<(String, String)>,
    Json(body): Json<RequestBody>,
) -> Response {
    let asked = runs
        .request_secret(&actor, &run_id, &node_id, body.iter, &body.name)
        .await;
    match asked {
        Ok(requested) => Json(serde_json::json!({
            "ok": true,
            "name": body.name,
            "given": requested == Requested::Given,
        }))
        .into_response(),
        Err(refusal) => request_refused(refusal, &run_id, &node_id, &body.name),
    }
}

pub(super) async fn refuse(
    State(runs): State<Arc<Runs>>,
    Extension(actor): Extension<Actor>,
    Path((run_id, node_id, name)): Path<(String, String, String)>,
) -> Response {
    match runs.refuse_secret(&actor, &run_id, &node_id, &name).await {
        Ok(()) => Json(serde_json::json!({ "ok": true, "name": name })).into_response(),
        Err(refusal) => request_refused(refusal, &run_id, &node_id, &name),
    }
}

fn request_refused(refusal: RequestRefusal, run_id: &str, node_id: &str, name: &str) -> Response {
    match refusal {
        RequestRefusal::Denied(denied) => denied.into_response(),
        RequestRefusal::Unread(answer) => *answer,
        RequestRefusal::Invalid(why) => refused(StatusCode::BAD_REQUEST, "invalid_secret", &why),
        RequestRefusal::Wait(wait, iter) => {
            let status = match wait.is_not_found() {
                true => StatusCode::NOT_FOUND,
                false => StatusCode::CONFLICT,
            };
            refused(status, wait.slug(), &wait.message(run_id, node_id, iter))
        }
        RequestRefusal::WaitsForAnother(other) => refused(
            StatusCode::CONFLICT,
            "secret_already_requested",
            &format!("node {node_id} already waits for the secret {other}: one at a time"),
        ),
        RequestRefusal::NotRequested => refused(
            StatusCode::CONFLICT,
            "secret_not_requested",
            &format!("node {node_id} does not wait for the secret {name}"),
        ),
    }
}

fn refused(status: StatusCode, code: &str, message: &str) -> Response {
    let body = serde_json::json!({ "error": code, "message": message });
    (status, Json(body)).into_response()
}
