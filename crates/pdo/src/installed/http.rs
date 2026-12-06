//! The gestures on the instance's extensions, over HTTP:
//!
//! - `GET /installed-extensions`: every extension of the instance (compiled
//!   or installed, its version, its state) as [`ExtensionView`]s;
//! - `GET /installed-extensions/contract`: the instance's Version de contrat
//!   ([`ContractView`]);
//! - `POST /installed-extensions` `{"path": "<folder or executable>"}`: install
//!   an extension from a file on the daemon's machine (`201` and its view);
//! - `POST /installed-extensions/<id>/restart`;
//! - `DELETE /installed-extensions/<id>` (`204`).
//!
//! The three gestures are Opérations hors Projet on
//! [`ResourceKind::InstalledExtension`], asked to the rights extensions like
//! the core's: refused, `403` with the sentence of the refusal.
//!
//! ROUTER TRAP: `/installed-extensions` is a top-level prefix of the vite dev
//! proxy whitelist (`frontend/vite.config.ts`).

use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use pdo_kernel::authorization::authorize;
use pdo_kernel::extension_host::ExtensionHost;
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use serde::Deserialize;

use super::refusal::Refusal;
use super::supervisor::ExtensionSupervisor;
use super::view::{ContractView, ExtensionView};

#[derive(Clone)]
struct Gestures {
    host: Arc<dyn ExtensionHost>,
    supervisor: Arc<ExtensionSupervisor>,
}

pub(crate) fn router(host: Arc<dyn ExtensionHost>, supervisor: Arc<ExtensionSupervisor>) -> Router {
    Router::new()
        .route("/installed-extensions", get(list).post(install))
        .route("/installed-extensions/contract", get(contract))
        .route("/installed-extensions/{id}", axum::routing::delete(remove))
        .route("/installed-extensions/{id}/restart", post(restart))
        .with_state(Gestures { host, supervisor })
}

#[derive(Deserialize)]
struct InstallRequest {
    path: String,
}

async fn list(State(gestures): State<Gestures>) -> Json<Vec<ExtensionView>> {
    Json(gestures.supervisor.list())
}

async fn contract() -> Json<ContractView> {
    Json(ContractView::current())
}

async fn install(
    State(gestures): State<Gestures>,
    Extension(actor): Extension<Actor>,
    Json(request): Json<InstallRequest>,
) -> Response {
    let operation = Operation::new(ResourceKind::InstalledExtension, Verb::Create);
    if let Err(denied) = authorize(gestures.host.as_ref(), &actor, &operation) {
        return denied.into_response();
    }
    match gestures
        .supervisor
        .install_from_file(&PathBuf::from(request.path))
        .await
    {
        Ok(view) => (StatusCode::CREATED, Json(view)).into_response(),
        Err(refusal) => refused(refusal),
    }
}

async fn restart(
    State(gestures): State<Gestures>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<String>,
) -> Response {
    let operation = Operation::new(
        ResourceKind::InstalledExtension,
        Verb::Action("restart".into()),
    )
    .on(&id);
    if let Err(denied) = authorize(gestures.host.as_ref(), &actor, &operation) {
        return denied.into_response();
    }
    match gestures.supervisor.restart(&id).await {
        Ok(view) => Json(view).into_response(),
        Err(refusal) => refused(refusal),
    }
}

async fn remove(
    State(gestures): State<Gestures>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<String>,
) -> Response {
    let operation = Operation::new(ResourceKind::InstalledExtension, Verb::Delete).on(&id);
    if let Err(denied) = authorize(gestures.host.as_ref(), &actor, &operation) {
        return denied.into_response();
    }
    match gestures.supervisor.remove(&id).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(refusal) => refused(refusal),
    }
}

/// `{"error": <slug>, "message": <sentence>}` with the status of the refusal.
fn refused(refusal: Refusal) -> Response {
    let status = match &refusal {
        Refusal::NotFound(_) | Refusal::UnknownId(_) => StatusCode::NOT_FOUND,
        Refusal::IdTaken { .. } | Refusal::Compiled(_) => StatusCode::CONFLICT,
        Refusal::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
        Refusal::Disk(_) => StatusCode::INTERNAL_SERVER_ERROR,
        Refusal::NoExecutable(_)
        | Refusal::Handshake(_)
        | Refusal::Invalid(_)
        | Refusal::Reserved(_) => StatusCode::UNPROCESSABLE_ENTITY,
    };
    let body = serde_json::json!({ "error": refusal.slug(), "message": refusal.to_string() });
    (status, Json(body)).into_response()
}
