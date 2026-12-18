//! The front of the daemon's router: a request whose `Host` is the origin of a
//! mount de port goes to its app, in HTTP/1.1 or through an upgrade
//! (WebSocket), and never further into the daemon. Every other request goes
//! on to PDO.
//!
//! Before the proxy, the request shows the mount's cookie (`mount_entry`):
//! the entry through PDO. At PDO's own origin, the same-site guard.
//!
//! The proxy streams the bodies as they come and never rewrites them. It
//! rewrites the `Host` (the app's own), adds the `X-Forwarded-*` headers, and
//! replaces the app's framing headers so only PDO may frame it.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, StatusCode, Uri, Version};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use hyper_util::rt::TokioIo;

use super::mount_entry;
use crate::application::ports::DialError;
use crate::application::route_port_mount::HostRoute;
use crate::domain::page_mount::PageMount;
use crate::domain::port_proxy::{
    connection_names, framed_only_by, is_hop_by_hop, no_answer_page, not_found_page,
    unreachable_page, without_mount_cookie,
};
use crate::domain::same_site::is_public_url_origin;
use crate::Platform;

const X_FORWARDED_HOST: HeaderName = HeaderName::from_static("x-forwarded-host");
const X_FORWARDED_PROTO: HeaderName = HeaderName::from_static("x-forwarded-proto");
const X_FORWARDED_FOR: HeaderName = HeaderName::from_static("x-forwarded-for");
const X_FRAME_OPTIONS: HeaderName = HeaderName::from_static("x-frame-options");

/// The middleware in front of the daemon's router (outermost: before the
/// Actor is identified, the answers compressed, the WebSocket origins
/// checked).
pub async fn dispatch(
    State(platform): State<Arc<Platform>>,
    request: Request,
    next: Next,
) -> Response {
    let Some(host) = request_host(&request) else {
        return pdo(&platform, request, next).await;
    };
    match platform.route_port_mount.route(&host).await {
        Ok(HostRoute::Pdo) => pdo(&platform, request, next).await,
        Ok(HostRoute::NotFound { label, pdo_origin }) => {
            html(StatusCode::NOT_FOUND, not_found_page(&label), &pdo_origin)
        }
        Ok(HostRoute::Mount {
            mount,
            port,
            pdo_origin,
        }) => {
            let request = match mount_entry::admit(&platform, &mount, &pdo_origin, request).await {
                Ok(admitted) => admitted,
                Err(answer) => return *answer,
            };
            let (request, session) = request;
            let target = Target {
                platform: &platform,
                session: &session,
                mount: &mount,
                port,
                host: &host,
                pdo_origin: &pdo_origin,
            };
            proxy(target, request).await
        }
        Err(e) => {
            tracing::error!("failed to read the port mount of {host}: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

/// A request to PDO's own origin: on into the daemon, unless the same-site
/// guard refuses it.
async fn pdo(platform: &Platform, request: Request, next: Next) -> Response {
    let (mut parts, body) = request.into_parts();
    if let Some(refusal) = mount_entry::same_site_refusal(platform, &parts).await {
        return refusal;
    }
    own_upgrade(platform, &mut parts).await;
    next.run(Request::from_parts(parts, body)).await
}

/// A WebSocket upgrade sent from the origin of the Public URL is PDO's own page: its
/// `Origin` is dropped, so the WebSocket guards of the daemon (#564), which
/// know only `localhost` and `PDO_ALLOWED_WS_ORIGINS`, take it as same-origin.
/// PDO served at `http://pdo.localhost:<port>` (to frame a mount de port in
/// local) keeps its live updates and its terminals without more setup.
async fn own_upgrade(platform: &Platform, parts: &mut axum::http::request::Parts) {
    let websocket = parts.method == axum::http::Method::GET
        && parts
            .headers
            .get(header::UPGRADE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.eq_ignore_ascii_case("websocket"));
    if !websocket {
        return;
    }
    let headers = &mut parts.headers;
    let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else {
        return;
    };
    if is_public_url_origin(origin, &platform.public_url().await) {
        headers.remove(header::ORIGIN);
    }
}

/// The `Host` a request names: its header, else the authority of its URI.
fn request_host(request: &Request) -> Option<String> {
    request
        .headers()
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
        .or_else(|| request.uri().authority().map(|a| a.to_string()))
}

/// The mount a request goes to, and where it came from.
struct Target<'a> {
    platform: &'a Arc<Platform>,
    /// The session of the mount's cookie the request showed.
    session: &'a str,
    mount: &'a PageMount,
    port: u16,
    /// The `Host` the browser asked for: the mount's origin.
    host: &'a str,
    pdo_origin: &'a str,
}

async fn proxy(target: Target<'_>, mut request: Request) -> Response {
    let upgrade = upgrade_of(request.headers());
    let client_upgrade = upgrade.is_some().then(|| hyper::upgrade::on(&mut request));
    let stream = match target
        .platform
        .route_port_mount
        .dial(target.mount, target.port)
        .await
    {
        Ok(stream) => stream,
        Err(e) => return unreachable(&target.mount.name, &e, target.pdo_origin),
    };
    let unanswered = |reason: String| {
        tracing::info!("port mount {} gave no answer: {reason}", target.mount.name);
        html(
            StatusCode::BAD_GATEWAY,
            no_answer_page(&target.mount.name, target.port, &reason),
            target.pdo_origin,
        )
    };
    let (mut sender, connection) =
        match hyper::client::conn::http1::handshake::<_, Body>(TokioIo::new(stream)).await {
            Ok(handshake) => handshake,
            Err(e) => return unanswered(e.to_string()),
        };
    let name = target.mount.name.clone();
    tokio::spawn(async move {
        if let Err(e) = connection.with_upgrades().await {
            tracing::debug!("the connection to port mount {name} ended: {e}");
        }
    });
    let outgoing = upstream_request(&target, request, upgrade.as_ref());
    let mut response = match sender.send_request(outgoing).await {
        Ok(response) => response,
        Err(e) => return unanswered(e.to_string()),
    };
    if response.status() == StatusCode::SWITCHING_PROTOCOLS {
        if let Some(client_upgrade) = client_upgrade {
            let app_upgrade = hyper::upgrade::on(&mut response);
            let name = target.mount.name.clone();
            let ended = session_ended(&target);
            tokio::spawn(async move {
                match (client_upgrade.await, app_upgrade.await) {
                    (Ok(client), Ok(app)) => {
                        let (mut client, mut app) = (TokioIo::new(client), TokioIo::new(app));
                        tokio::select! {
                            _ = tokio::io::copy_bidirectional(&mut client, &mut app) => {}
                            () = ended => {
                                tracing::info!("a WebSocket of port mount {name} closed: its session ended");
                            }
                        }
                    }
                    (Err(e), _) | (_, Err(e)) => {
                        tracing::debug!("the upgrade of port mount {name} failed: {e}");
                    }
                }
            });
        }
    }
    downstream_response(response, target.pdo_origin)
}

/// How often an open WebSocket checks its session: an unmount, or a Droit
/// withdrawn, closes it within that delay (and [`RIGHTS_KEPT`]).
///
/// [`RIGHTS_KEPT`]: crate::domain::mount_access::RIGHTS_KEPT
const TUNNEL_CHECK: std::time::Duration = std::time::Duration::from_secs(1);

/// Resolves once the session of `target` no longer lets it into its mount.
fn session_ended(target: &Target<'_>) -> impl std::future::Future<Output = ()> + Send + 'static {
    let platform = target.platform.clone();
    let mount = target.mount.clone();
    let session = target.session.to_string();
    async move {
        loop {
            tokio::time::sleep(TUNNEL_CHECK).await;
            if !platform.enter_port_mount.admits(&mount, &session) {
                return;
            }
        }
    }
}

/// The protocol a request asks to upgrade to (`Upgrade`, with a `Connection:
/// upgrade`), if any.
fn upgrade_of(headers: &HeaderMap) -> Option<HeaderValue> {
    let named = connection_names(&header_strs(headers, &header::CONNECTION));
    if !named.iter().any(|name| name == "upgrade") {
        return None;
    }
    headers.get(header::UPGRADE).cloned()
}

fn header_strs<'a>(headers: &'a HeaderMap, name: &HeaderName) -> Vec<&'a str> {
    headers
        .get_all(name)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .collect()
}

/// The headers of `headers` that cross to the other side: neither the hop's
/// own nor one its `Connection` names.
fn end_to_end(headers: &HeaderMap) -> HeaderMap {
    let named = connection_names(&header_strs(headers, &header::CONNECTION));
    let mut kept = HeaderMap::with_capacity(headers.len());
    for (name, value) in headers {
        if !is_hop_by_hop(name.as_str(), &named) {
            kept.append(name.clone(), value.clone());
        }
    }
    kept
}

/// The request the app receives: its own `Host`, the browser's in
/// `X-Forwarded-Host`, the mount's cookie removed.
fn upstream_request(
    target: &Target<'_>,
    request: Request,
    upgrade: Option<&HeaderValue>,
) -> Request {
    let peer = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|info| info.0.ip());
    let (parts, body) = request.into_parts();
    let mut headers = end_to_end(&parts.headers);
    let cookies = header_strs(&parts.headers, &header::COOKIE).join("; ");
    headers.remove(header::COOKIE);
    if let Some(cookie) = without_mount_cookie(&cookies).and_then(|c| c.parse().ok()) {
        headers.insert(header::COOKIE, cookie);
    }
    forwarded(&mut headers, &parts.headers, target, peer);
    if let Ok(host) = format!("127.0.0.1:{}", target.port).parse() {
        headers.insert(header::HOST, host);
    }
    if let Some(upgrade) = upgrade {
        headers.insert(header::CONNECTION, HeaderValue::from_static("upgrade"));
        headers.insert(header::UPGRADE, upgrade.clone());
    }
    let uri = parts
        .uri
        .path_and_query()
        .map_or("/", |path| path.as_str())
        .parse::<Uri>()
        .unwrap_or_else(|_| Uri::from_static("/"));
    let mut outgoing = Request::new(body);
    *outgoing.method_mut() = parts.method;
    *outgoing.uri_mut() = uri;
    *outgoing.version_mut() = Version::HTTP_11;
    *outgoing.headers_mut() = headers;
    outgoing
}

/// `X-Forwarded-Host` (the mount's origin), `X-Forwarded-Proto` (as a proxy
/// in front of PDO said, else the scheme of PDO's address), `X-Forwarded-For`
/// (the chain so far, then the peer).
fn forwarded(
    headers: &mut HeaderMap,
    incoming: &HeaderMap,
    target: &Target<'_>,
    peer: Option<IpAddr>,
) {
    if let Ok(host) = target.host.parse() {
        headers.insert(X_FORWARDED_HOST, host);
    }
    let proto = incoming
        .get(&X_FORWARDED_PROTO)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
        .unwrap_or_else(|| {
            let scheme = target.pdo_origin.split("://").next().unwrap_or("http");
            scheme.to_string()
        });
    if let Ok(proto) = proto.parse() {
        headers.insert(X_FORWARDED_PROTO, proto);
    }
    let mut chain: Vec<String> = header_strs(incoming, &X_FORWARDED_FOR)
        .into_iter()
        .map(str::to_string)
        .collect();
    chain.extend(peer.map(|ip| ip.to_string()));
    headers.remove(&X_FORWARDED_FOR);
    if chain.is_empty() {
        return;
    }
    if let Ok(chain) = HeaderValue::from_str(&chain.join(", ")) {
        headers.insert(X_FORWARDED_FOR, chain);
    }
}

/// The response the browser receives: the app's, streamed, without the hop's
/// own headers, framed by PDO only.
fn downstream_response(
    response: hyper::Response<hyper::body::Incoming>,
    pdo_origin: &str,
) -> Response {
    let (mut parts, body) = response.into_parts();
    let upgrade = parts.headers.get(header::UPGRADE).cloned();
    let mut headers = end_to_end(&parts.headers);
    if parts.status == StatusCode::SWITCHING_PROTOCOLS {
        headers.insert(header::CONNECTION, HeaderValue::from_static("upgrade"));
        if let Some(upgrade) = upgrade {
            headers.insert(header::UPGRADE, upgrade);
        }
    }
    headers.remove(X_FRAME_OPTIONS);
    let policies = framed_only_by(
        &header_strs(&parts.headers, &header::CONTENT_SECURITY_POLICY),
        pdo_origin,
    );
    headers.remove(header::CONTENT_SECURITY_POLICY);
    for policy in policies {
        if let Ok(policy) = policy.parse() {
            headers.append(header::CONTENT_SECURITY_POLICY, policy);
        }
    }
    parts.headers = headers;
    Response::from_parts(parts, Body::new(body))
}

/// The 502 of an app that cannot be reached.
fn unreachable(name: &str, error: &DialError, pdo_origin: &str) -> Response {
    tracing::info!("port mount unreachable: {error}");
    html(
        StatusCode::BAD_GATEWAY,
        unreachable_page(name, error.cause, error.port, &error.machine, &error.reason),
        pdo_origin,
    )
}

/// A page of PDO's own, framed by `frame_ancestors` only (PDO's origin at a
/// mount's origin, as the app it stands for; `'self'` at PDO's), and nothing
/// loaded but its inline style.
pub(super) fn html(status: StatusCode, page: String, frame_ancestors: &str) -> Response {
    let policy =
        format!("default-src 'none'; style-src 'unsafe-inline'; frame-ancestors {frame_ancestors}");
    (
        status,
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8".to_string()),
            (header::CACHE_CONTROL, "no-store".to_string()),
            (header::CONTENT_SECURITY_POLICY, policy),
        ],
        page,
    )
        .into_response()
}
