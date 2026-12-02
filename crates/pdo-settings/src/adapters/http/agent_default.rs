//! `GET` and `PUT /actors/me/agent-default`: the caller's Défaut d'un Acteur
//! (CORE-381), never another Actor's. A body that is not the document is a
//! `400` naming what is wrong, rather than axum's opaque `422`.

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use pdo_kernel::Actor;

use super::refusal;
use crate::application::SettingsError;
use crate::domain::agent_default::ActorAgentDefault;
use crate::Settings;

pub(super) async fn get(
    State(settings): State<Arc<Settings>>,
    Extension(actor): Extension<Actor>,
) -> Response {
    match settings.agent_default(&actor).await {
        Ok(document) => Json(document).into_response(),
        Err(e) => refusal(e),
    }
}

pub(super) async fn put(
    State(settings): State<Arc<Settings>>,
    Extension(actor): Extension<Actor>,
    body: Bytes,
) -> Response {
    let document = match serde_json::from_slice::<ActorAgentDefault>(&body) {
        Ok(document) => document,
        Err(e) => {
            return refusal(SettingsError::Invalid(format!(
                "invalid agent default: {e}"
            )))
        }
    };
    match settings.set_agent_default(&actor, document).await {
        Ok(document) => Json(document).into_response(),
        Err(e) => refusal(e),
    }
}
