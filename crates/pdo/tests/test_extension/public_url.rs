//! The instance's Public URL as the test extension reads it through its
//! `Host` (API 0.40): the core's fixture for `Host::public_url`.
//!
//! - `GET /ext/test/public-url`: `{"public_url": <url>}`;
//! - `pdo ext test public-url`: the URL alone on stdout, read from the
//!   thread of `run_cli`.

use pdo::extension_api::axum::http::StatusCode;
use pdo::extension_api::axum::response::{IntoResponse, Response};
use pdo::extension_api::axum::routing::get;
use pdo::extension_api::axum::{Json, Router};
use pdo::extension_api::CliOutput;
use serde_json::json;

use super::creation::Creation;

const NO_HOST: &str = "the test extension has no Host yet";

pub(super) fn routes(creation: Creation) -> Router {
    Router::new().route(
        "/public-url",
        get(move || {
            let host = creation.host();
            async move { answer(host).await }
        }),
    )
}

async fn answer(host: Option<std::sync::Arc<dyn pdo::extension_api::Host>>) -> Response {
    match host {
        Some(host) => Json(json!({ "public_url": host.public_url().await })).into_response(),
        None => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "error": NO_HOST })),
        )
            .into_response(),
    }
}

/// `pdo ext test public-url`: `run_cli` runs on a blocking thread of the
/// daemon's runtime, so it drives the read with `Handle::block_on`.
pub(super) fn cli(creation: &Creation) -> CliOutput {
    match creation.host() {
        Some(host) => {
            let url = tokio::runtime::Handle::current().block_on(host.public_url());
            CliOutput::success(format!("{url}\n"))
        }
        None => CliOutput::failure(1, format!("{NO_HOST}\n")),
    }
}
