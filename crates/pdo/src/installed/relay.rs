//! The relay of `/ext/<id>/…` to an installed extension's own router.
//!
//! Resolved on every request against the live registry, so an extension that
//! is installed or removed while the daemon runs answers (or stops answering)
//! at once. The request reaches the extension as a nested router would see it:
//! the `/ext/<id>` prefix cut, the method, the headers and the streamed body
//! unchanged, plus the Actor the daemon resolved ([`ACTOR_HEADER`]) and the
//! URI as received ([`ORIGINAL_URI_HEADER`]); the headers of the channel the
//! caller may have sent are dropped first, so it cannot speak as the daemon.
//! A WebSocket (or any) upgrade is tunnelled byte for byte.

use axum::body::Body;
use axum::extract::{OriginalUri, Request};
use axum::http::{header, HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use hyper::upgrade::OnUpgrade;
use hyper_util::rt::TokioIo;
use pdo_extension_api::channel::{
    ACTOR_HEADER, NO_ROUTE_HEADER, ORIGINAL_URI_HEADER, SECRET_HEADER,
};
use pdo_extension_api::Actor;

use super::supervisor::{Lookup, Target};
use super::ExtensionSupervisor;

/// Relay `request`, which names extension `id`, if it is an installed one.
/// `None`: no installed extension has that id (the caller answers).
pub(crate) async fn relay(
    supervisor: &ExtensionSupervisor,
    id: &str,
    mut request: Request,
) -> Option<Response> {
    let target = match supervisor.lookup(id) {
        Lookup::Absent => return None,
        Lookup::Down(why) => return Some(unavailable(id, &why)),
        Lookup::Ready(target) => target,
    };
    let original = request
        .extensions()
        .get::<OriginalUri>()
        .map(|OriginalUri(uri)| uri.clone())
        .unwrap_or_else(|| request.uri().clone());
    let actor = request.extensions().get::<Actor>().cloned();
    // Taken before the request is consumed: the client's side of an upgrade.
    let client_upgrade = request.extensions_mut().remove::<OnUpgrade>();
    let outgoing = outgoing(request, &original, id, &target, actor.as_ref());
    let mut answer = match super::channel::send(&target.socket, outgoing).await {
        Ok(answer) => answer,
        Err(e) => {
            tracing::warn!("extension `{id}` did not answer: {e:#}");
            return Some(unavailable(id, "it does not answer"));
        }
    };
    if answer.headers().contains_key(NO_ROUTE_HEADER) {
        return Some(not_found(id, original.path()));
    }
    if answer.status() == StatusCode::SWITCHING_PROTOCOLS {
        if let Some(client_upgrade) = client_upgrade {
            let extension_upgrade = hyper::upgrade::on(&mut answer);
            tunnel(id.to_string(), client_upgrade, extension_upgrade);
        }
    }
    Some(answer.map(Body::new))
}

/// The request the extension's router receives.
fn outgoing(
    request: Request,
    original: &axum::http::Uri,
    id: &str,
    target: &Target,
    actor: Option<&Actor>,
) -> hyper::Request<Body> {
    let (mut parts, body) = request.into_parts();
    let prefix = format!("/ext/{id}");
    let path = original.path().strip_prefix(prefix.as_str()).unwrap_or("/");
    let path = if path.is_empty() { "/" } else { path };
    let uri = match original.query() {
        Some(query) => format!("{path}?{query}"),
        None => path.to_string(),
    };
    parts.uri = uri
        .parse()
        .unwrap_or_else(|_| "/".parse().expect("a valid URI"));
    for name in [SECRET_HEADER, ACTOR_HEADER, ORIGINAL_URI_HEADER] {
        parts.headers.remove(name);
    }
    // A fresh `Host` is set by the connection; the caller's is not the socket's.
    parts.headers.remove(header::HOST);
    parts.headers.insert(
        HeaderName::from_static(SECRET_HEADER),
        HeaderValue::from_str(&target.secret).expect("a hex secret"),
    );
    if let Some(actor) = actor {
        if let Ok(json) = serde_json::to_string(actor) {
            if let Ok(value) = HeaderValue::from_str(&json) {
                parts
                    .headers
                    .insert(HeaderName::from_static(ACTOR_HEADER), value);
            }
        }
    }
    if let Ok(value) = HeaderValue::from_str(&original.to_string()) {
        parts
            .headers
            .insert(HeaderName::from_static(ORIGINAL_URI_HEADER), value);
    }
    // Axum's own bookkeeping is not the extension's to read.
    parts.extensions = axum::http::Extensions::new();
    hyper::Request::from_parts(parts, body)
}

/// Copy bytes both ways between the client's upgraded connection and the
/// extension's, until one of them closes.
fn tunnel(
    id: String,
    client: OnUpgrade,
    extension: impl std::future::Future<Output = hyper::Result<hyper::upgrade::Upgraded>>
        + Send
        + 'static,
) {
    tokio::spawn(async move {
        let (client, extension) = match tokio::join!(client, extension) {
            (Ok(client), Ok(extension)) => (client, extension),
            (client, extension) => {
                tracing::debug!(
                    "upgrade through extension `{id}` failed: client {:?}, extension {:?}",
                    client.err(),
                    extension.err()
                );
                return;
            }
        };
        let (mut client, mut extension) = (TokioIo::new(client), TokioIo::new(extension));
        let _ = tokio::io::copy_bidirectional(&mut client, &mut extension).await;
    });
}

/// `502` when the extension is registered but cannot answer.
fn unavailable(id: &str, why: &str) -> Response {
    let message = format!("extension `{id}` is unavailable: {why}");
    let body =
        serde_json::json!({ "error": "extension_unavailable", "message": message, "id": id });
    (StatusCode::BAD_GATEWAY, Json(body)).into_response()
}

/// `404` for a `path` the extension does not serve: the answer of a compiled
/// extension (`extensions::not_found`).
fn not_found(id: &str, path: &str) -> Response {
    let message = format!("extension `{id}` serves no `{path}`");
    let body = serde_json::json!({ "error": "not_found", "message": message, "id": id });
    (StatusCode::NOT_FOUND, Json(body)).into_response()
}
