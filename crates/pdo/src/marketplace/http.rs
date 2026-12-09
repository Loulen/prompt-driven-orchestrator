//! The gestures on the Sources and the Marketplace, over HTTP:
//!
//! - `GET /extension-sources`, `POST /extension-sources` (`{repo, token?}`:
//!   `owner/name` or the https address of an index),
//!   `DELETE /extension-sources/<source>`,
//!   `PUT /extension-sources/<source>/token` (`{token}`),
//!   `POST /extension-sources/refresh` and `…/<source>/refresh`, where
//!   `<source>` is the Source as ONE percent-encoded path segment (`owner%2Fname`,
//!   `https%3A%2F%2Fhost%2Findex.json`);
//! - `GET /marketplace`, `GET /marketplace/readme?source=&id=`,
//!   `POST /marketplace/install` (`{source, id, version, confirmed}`),
//!   `POST /marketplace/update` (`{source, id, version, confirmed}`): run another
//!   version, an older one included, of an installed extension. A roll back,
//!   an extension that answers authorization or identity, or a version that
//!   does more than the running one, needs `confirmed` (else `422` with the
//!   `consequences` to show).
//!
//! Reads are open. Adding, removing, replacing a token and reading again are
//! Opérations hors Projet on [`ResourceKind::ExtensionSource`]; an install is
//! the `create` of [`ResourceKind::InstalledExtension`], like an install from a
//! file. Refused: `403` with the sentence of the refusal.
//!
//! ROUTER TRAP: `/extension-sources` and `/marketplace` are top-level prefixes
//! of the vite dev proxy whitelist (`frontend/vite.config.ts`).

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};
use pdo_kernel::authorization::authorize;
use pdo_kernel::extension_host::ExtensionHost;
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use serde::Deserialize;

use super::error::MarketError;
use super::service::Marketplace;
use super::view::{AddSourceRequest, InstallRequest, ReplaceTokenRequest, SwitchRequest};
use crate::installed::Refusal;

#[derive(Clone)]
struct State_ {
    host: Arc<dyn ExtensionHost>,
    market: Arc<Marketplace>,
}

pub(crate) fn router(host: Arc<dyn ExtensionHost>, market: Arc<Marketplace>) -> Router {
    Router::new()
        .route("/extension-sources", get(sources).post(add))
        .route("/extension-sources/refresh", post(refresh_all))
        .route("/extension-sources/{source}", axum::routing::delete(remove))
        .route("/extension-sources/{source}/token", put(replace_token))
        .route("/extension-sources/{source}/refresh", post(refresh_one))
        .route("/marketplace", get(listing))
        .route("/marketplace/readme", get(readme))
        .route("/marketplace/install", post(install))
        .route("/marketplace/update", post(update))
        .with_state(State_ { host, market })
}

/// Ask the rights extensions; `Err` is the `403` to answer.
fn allowed(state: &State_, actor: &Actor, operation: Operation) -> Result<(), Box<Response>> {
    authorize(state.host.as_ref(), actor, &operation).map_err(|d| Box::new(d.into_response()))
}

fn source_operation(verb: Verb, source: Option<&str>) -> Operation {
    let operation = Operation::new(ResourceKind::ExtensionSource, verb);
    match source {
        Some(source) => operation.on(source),
        None => operation,
    }
}

async fn sources(State(state): State<State_>) -> Response {
    match state.market.sources().await {
        Ok(views) => Json(views).into_response(),
        Err(e) => refused(e),
    }
}

async fn add(
    State(state): State<State_>,
    Extension(actor): Extension<Actor>,
    Json(request): Json<AddSourceRequest>,
) -> Response {
    if let Err(denied) = allowed(&state, &actor, source_operation(Verb::Create, None)) {
        return *denied;
    }
    match state
        .market
        .add(&request.repo, request.token.as_deref())
        .await
    {
        Ok(view) => (StatusCode::CREATED, Json(view)).into_response(),
        Err(e) => refused(e),
    }
}

async fn remove(
    State(state): State<State_>,
    Extension(actor): Extension<Actor>,
    Path(source): Path<String>,
) -> Response {
    if let Err(denied) = allowed(
        &state,
        &actor,
        source_operation(Verb::Delete, Some(&source)),
    ) {
        return *denied;
    }
    match state.market.remove(&source).await {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => refused(e),
    }
}

async fn replace_token(
    State(state): State<State_>,
    Extension(actor): Extension<Actor>,
    Path(source): Path<String>,
    Json(request): Json<ReplaceTokenRequest>,
) -> Response {
    if let Err(denied) = allowed(
        &state,
        &actor,
        source_operation(Verb::Update, Some(&source)),
    ) {
        return *denied;
    }
    match state.market.replace_token(&source, &request.token).await {
        Ok(view) => Json(view).into_response(),
        Err(e) => refused(e),
    }
}

fn refresh_operation(source: Option<&str>) -> Operation {
    source_operation(Verb::Action("refresh".into()), source)
}

async fn refresh_all(State(state): State<State_>, Extension(actor): Extension<Actor>) -> Response {
    if let Err(denied) = allowed(&state, &actor, refresh_operation(None)) {
        return *denied;
    }
    match state.market.refresh(None).await {
        Ok(views) => Json(views).into_response(),
        Err(e) => refused(e),
    }
}

async fn refresh_one(
    State(state): State<State_>,
    Extension(actor): Extension<Actor>,
    Path(source): Path<String>,
) -> Response {
    if let Err(denied) = allowed(&state, &actor, refresh_operation(Some(&source))) {
        return *denied;
    }
    match state.market.refresh(Some(&source)).await {
        Ok(mut views) => Json(views.remove(0)).into_response(),
        Err(e) => refused(e),
    }
}

async fn listing(State(state): State<State_>) -> Response {
    match state.market.listing().await {
        Ok(view) => Json(view).into_response(),
        Err(e) => refused(e),
    }
}

#[derive(Deserialize)]
struct ReadmeQuery {
    source: String,
    id: String,
}

async fn readme(State(state): State<State_>, Query(query): Query<ReadmeQuery>) -> Response {
    match state.market.readme(&query.source, &query.id).await {
        Ok(view) => Json(view).into_response(),
        Err(e) => refused(e),
    }
}

async fn install(
    State(state): State<State_>,
    Extension(actor): Extension<Actor>,
    Json(request): Json<InstallRequest>,
) -> Response {
    let operation = Operation::new(ResourceKind::InstalledExtension, Verb::Create);
    if let Err(denied) = allowed(&state, &actor, operation) {
        return *denied;
    }
    match state.market.install(&request).await {
        Ok(view) => (StatusCode::CREATED, Json(view)).into_response(),
        Err(e) => refused(e),
    }
}

async fn update(
    State(state): State<State_>,
    Extension(actor): Extension<Actor>,
    Json(request): Json<SwitchRequest>,
) -> Response {
    let operation = Operation::new(ResourceKind::InstalledExtension, Verb::Update).on(&request.id);
    if let Err(denied) = allowed(&state, &actor, operation) {
        return *denied;
    }
    match state.market.switch(&request).await {
        Ok(view) => Json(view).into_response(),
        Err(e) => refused(e),
    }
}

/// `{"error": <slug>, "message": <sentence>}` with the status of the refusal;
/// a confirmation that is missing also carries the `powers` to show.
fn refused(error: MarketError) -> Response {
    let status = match &error {
        MarketError::Invalid(_)
        | MarketError::Incompatible(_)
        | MarketError::ConfirmationRequired { .. }
        | MarketError::Mismatch(_) => StatusCode::UNPROCESSABLE_ENTITY,
        MarketError::NotFound(_) => StatusCode::NOT_FOUND,
        MarketError::AlreadyAdded(_) => StatusCode::CONFLICT,
        MarketError::Source(_) => StatusCode::BAD_GATEWAY,
        MarketError::Disk(_) => StatusCode::INTERNAL_SERVER_ERROR,
        MarketError::Refused(refusal) => match refusal {
            Refusal::NotFound(_) | Refusal::UnknownId(_) | Refusal::NoData(_) => {
                StatusCode::NOT_FOUND
            }
            Refusal::IdTaken { .. } | Refusal::Compiled(_) | Refusal::StillInstalled(_) => {
                StatusCode::CONFLICT
            }
            Refusal::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
            Refusal::Disk(_) => StatusCode::INTERNAL_SERVER_ERROR,
            _ => StatusCode::UNPROCESSABLE_ENTITY,
        },
    };
    let mut body = serde_json::json!({ "error": error.slug(), "message": error.to_string() });
    if let MarketError::ConfirmationRequired { powers, .. } = &error {
        body["powers"] = serde_json::json!(powers);
    }
    if let MarketError::Refused(Refusal::Consequences(what)) = &error {
        body["consequences"] = serde_json::json!(what);
    }
    (status, Json(body)).into_response()
}
