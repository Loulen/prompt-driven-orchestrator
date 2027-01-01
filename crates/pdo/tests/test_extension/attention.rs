//! The mark of the test extension's Settings page (contract 1.10): the page's
//! counter, which marks its entry of the Settings and the Settings' icon.
//!
//! - `GET /ext/test/attention`: the [`PageCounter`], `0` to start with;
//! - `PUT /ext/test/attention {"count": 1, "detail"?: "…"}` changes it, and
//!   publishes [`ATTENTION_CHANGED`], so the core reads it again.

use std::sync::{Arc, Mutex};

use pdo::extension_api::axum::routing::get;
use pdo::extension_api::axum::{Json, Router};
use pdo::extension_api::{ExtensionEvent, PageCounter};
use serde_json::{json, Value};

use super::creation::Creation;

/// The event a change of the mark publishes.
pub const ATTENTION_CHANGED: &str = "attention_changed";

pub(super) fn routes(creation: Creation) -> Router {
    let read = Arc::new(Mutex::new(PageCounter::new(0)));
    let write = read.clone();
    Router::new().route(
        "/attention",
        get(move || {
            let counter = read.lock().unwrap().clone();
            async move { Json(json!(counter)) }
        })
        .put(move |Json(body): Json<Value>| {
            let count = body["count"].as_u64().unwrap_or(0) as u32;
            let counter = match body["detail"].as_str() {
                Some(detail) => PageCounter::new(count).with_detail(detail),
                None => PageCounter::new(count),
            };
            *write.lock().unwrap() = counter.clone();
            if let Some(host) = creation.host() {
                host.publish(ExtensionEvent::new(
                    ATTENTION_CHANGED,
                    json!({ "count": count }),
                ));
            }
            async move { Json(json!(counter)) }
        }),
    )
}
