//! The versions of the harnesses as the test extension reads them through its
//! `Host`: the core's fixture for `Host::harness_versions`.
//!
//! - `GET /ext/test/harness-versions`: `{"host": {<harness>: <version>},
//!   "runners": {<runner id>: {<harness>: <version>}}}`, a Runner that
//!   declares none absent from `runners`.

use pdo::extension_api::axum::http::StatusCode;
use pdo::extension_api::axum::response::{IntoResponse, Response};
use pdo::extension_api::axum::routing::get;
use pdo::extension_api::axum::{Json, Router};
use serde_json::json;

use super::creation::Creation;

pub(super) fn routes(creation: Creation) -> Router {
    Router::new().route(
        "/harness-versions",
        get(move || {
            let host = creation.host();
            async move { answer(host).await }
        }),
    )
}

async fn answer(host: Option<std::sync::Arc<dyn pdo::extension_api::Host>>) -> Response {
    match host {
        Some(host) => Json(host.harness_versions().await).into_response(),
        None => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "error": "the test extension has no Host yet" })),
        )
            .into_response(),
    }
}
