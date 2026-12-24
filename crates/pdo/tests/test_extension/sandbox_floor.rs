//! The Plancher imposé of the Sandbox as the test extension poses it through
//! its `Host`: the core's fixture for `Host::impose_sandbox`.
//!
//! - `PUT /ext/test/sandbox-floor {"floor": "sandboxed"}` poses it, `{"floor":
//!   null}` lifts it.
//! - `PDO_TEST_SANDBOX_FLOOR=sandboxed` (the demo daemon, or the process of the
//!   installed one) has it posed when the extension starts, as a real one does.

use pdo::extension_api::axum::http::StatusCode;
use pdo::extension_api::axum::response::{IntoResponse, Response};
use pdo::extension_api::axum::routing::put;
use pdo::extension_api::axum::{Json, Router};
use pdo::extension_api::{Host, SandboxFloor};
use serde_json::{json, Value};

use super::creation::Creation;

/// Poses the floor the environment names, from `Extension::start`.
pub(super) fn at_start(host: &dyn Host) {
    if std::env::var("PDO_TEST_SANDBOX_FLOOR").as_deref() == Ok("sandboxed") {
        host.impose_sandbox(Some(SandboxFloor::Sandboxed));
    }
}

pub(super) fn routes(creation: Creation) -> Router {
    Router::new().route(
        "/sandbox-floor",
        put(move |Json(body): Json<Value>| {
            let host = creation.host();
            async move { impose(host.as_deref(), body) }
        }),
    )
}

fn impose(host: Option<&dyn Host>, body: Value) -> Response {
    let Ok(floor) = serde_json::from_value::<Option<SandboxFloor>>(body["floor"].clone()) else {
        let error = json!({ "error": "expected {\"floor\": \"sandboxed\" | null}" });
        return (StatusCode::BAD_REQUEST, Json(error)).into_response();
    };
    match host {
        Some(host) => {
            host.impose_sandbox(floor);
            Json(json!({ "floor": floor })).into_response()
        }
        None => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "error": "the test extension has no Host yet" })),
        )
            .into_response(),
    }
}
