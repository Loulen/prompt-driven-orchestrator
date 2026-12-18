//! The entry to a mount de port, and the same-site guard of PDO's origin.
//!
//! - `GET /pages/{name}/open[?to=<path>]`, at PDO's origin: a ticket for the
//!   person PDO identified, then a 302 to the mount's origin. Opened in a tab
//!   of the browser as in PDO's iframe.
//! - `/__pdo/enter?ticket=…&to=…`, at the mount's origin: the ticket traded
//!   for the cookie `__pdo_mount`, then a 302 to `/__pdo/check?to=…`, which
//!   sends on to `to` when the cookie came back, else shows why (a frame of
//!   another site drops it): never a loop through PDO.
//! - Any other request at the mount's origin shows a live cookie, or goes
//!   back through PDO (a WebSocket: a 401).
//! - At PDO's origin, a mutating request from another site, or a neighbour
//!   one (a mount's script), is a 403.

use std::sync::Arc;

use axum::extract::{Path as AxumPath, Query, Request, State};
use axum::http::request::Parts;
use axum::http::{header, HeaderMap, HeaderName, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Extension;
use pdo_kernel::Actor;
use serde::Deserialize;

use super::error;
use crate::application::enter_port_mount::OpenError;
use crate::domain::mount_access::{
    check_url, cookie_just_set, mount_cookies, open_url, relative_target, CHECK_PATH, ENTER_PATH,
};
use crate::domain::page_mount::PageMount;
use crate::domain::port_proxy::{cookie_lost_page, refused_page, spent_ticket_page};
use crate::domain::same_site::{needs_origins, origin_of, refused, Provenance};
use crate::Platform;

const SEC_FETCH_SITE: HeaderName = HeaderName::from_static("sec-fetch-site");
const SEC_FETCH_MODE: HeaderName = HeaderName::from_static("sec-fetch-mode");

#[derive(Deserialize)]
struct OpenQuery {
    #[serde(default)]
    to: Option<String>,
}

/// `GET /pages/{name}/open`: the ticket of a mount de port, for a browser's
/// navigation only (a tab, a frame): a script's `fetch` or image never gets
/// one. A mount de répertoire serves its file `open`, as any other.
pub(super) async fn open(
    State(platform): State<Arc<Platform>>,
    Extension(actor): Extension<Actor>,
    AxumPath(name): AxumPath<String>,
    request: Request,
) -> Response {
    let mount = match platform.enter_port_mount.mount(&name).await {
        Ok(mount) => mount,
        Err(e) => {
            tracing::error!("failed to read page mount {name}: {e}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let mount = match mount {
        Some(mount) if mount.port().is_some() => mount,
        _ => return super::pages::serve(&platform, &actor, &name, "open").await,
    };
    let fetch_mode = request.headers().get(SEC_FETCH_MODE);
    if fetch_mode.is_some_and(|mode| mode != "navigate") {
        return error(
            StatusCode::FORBIDDEN,
            "an entry link is opened by the browser, in a tab or a frame",
        );
    }
    let Ok(Query(query)) = Query::<OpenQuery>::try_from_uri(request.uri()) else {
        return error(StatusCode::BAD_REQUEST, "unreadable query");
    };
    let to = query.to.as_deref();
    match platform.enter_port_mount.open(&actor, &mount, to).await {
        Ok(location) => found(&location, None),
        Err(OpenError::Refused(denied)) if wants_a_page(request.headers()) => {
            super::port_proxy::html(
                StatusCode::FORBIDDEN,
                refused_page(denied.sentence()),
                "'self'",
            )
        }
        Err(OpenError::Refused(denied)) => denied.into_response(),
        Err(OpenError::NotFound) => StatusCode::NOT_FOUND.into_response(),
        Err(OpenError::BadTarget) => error(
            StatusCode::BAD_REQUEST,
            "`to` must be a path of the app, like /orders?id=3",
        ),
        Err(OpenError::Storage(e)) => {
            tracing::error!("failed to open port mount {name}: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

#[derive(Deserialize)]
struct EnterQuery {
    #[serde(default)]
    ticket: String,
    #[serde(default)]
    to: Option<String>,
}

#[derive(Deserialize)]
struct CheckQuery {
    #[serde(default)]
    to: Option<String>,
    #[serde(default)]
    at: Option<u64>,
}

/// `to` when it is a path of the app, else its root: never an open
/// redirection.
fn app_path(to: Option<&str>) -> String {
    relative_target(to).unwrap_or_else(|| "/".to_string())
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// At the origin of `mount`: the request and the session its cookie holds,
/// when it lets it through; else the answer (the cookie set, a way back
/// through PDO, a refusal).
pub(super) async fn admit(
    platform: &Platform,
    mount: &PageMount,
    pdo_origin: &str,
    request: Request,
) -> Result<(Request, String), Box<Response>> {
    let entry = &platform.enter_port_mount;
    let cookies: Vec<String> = mount_cookies(&header_strs(request.headers(), &header::COOKIE))
        .into_iter()
        .map(str::to_string)
        .collect();
    let cookies: Vec<&str> = cookies.iter().map(String::as_str).collect();
    if request.uri().path() == ENTER_PATH {
        let query = Query::<EnterQuery>::try_from_uri(request.uri())
            .map(|query| query.0)
            .unwrap_or(EnterQuery {
                ticket: String::new(),
                to: None,
            });
        if let Some(entered) = entry.enter(mount, &query.ticket, &cookies).await {
            // A cookie just set is checked before the app: a browser that
            // drops it reads why instead of going round through PDO.
            let to = match entered.set_cookie {
                Some(_) => check_url(&entered.to, unix_now()),
                None => entered.to,
            };
            return Err(Box::new(found(&to, entered.set_cookie.as_deref())));
        }
        // A reload of a spent link, with a live session: on to the app.
        if entry.admitted(mount, &cookies).is_some() {
            return Err(Box::new(found(&app_path(query.to.as_deref()), None)));
        }
        let again = open_url(pdo_origin, &mount.name, None);
        return Err(Box::new(super::port_proxy::html(
            StatusCode::FORBIDDEN,
            spent_ticket_page(&again),
            pdo_origin,
        )));
    }
    if request.uri().path() == CHECK_PATH {
        let query = Query::<CheckQuery>::try_from_uri(request.uri())
            .map(|query| query.0)
            .unwrap_or(CheckQuery { to: None, at: None });
        let to = app_path(query.to.as_deref());
        if entry.admitted(mount, &cookies).is_some() {
            return Err(Box::new(found(&to, None)));
        }
        let again = open_url(pdo_origin, &mount.name, Some(&to));
        if !cookie_just_set(query.at, unix_now()) {
            return Err(Box::new(found(&again, None)));
        }
        return Err(Box::new(super::port_proxy::html(
            StatusCode::FORBIDDEN,
            cookie_lost_page(&again),
            pdo_origin,
        )));
    }
    if let Some(session) = entry.admitted(mount, &cookies) {
        return Ok((request, session));
    }
    if request.headers().contains_key(header::UPGRADE) {
        return Err(Box::new(StatusCode::UNAUTHORIZED.into_response()));
    }
    let to = request.uri().path_and_query().map(|path| path.as_str());
    Err(Box::new(found(
        &open_url(pdo_origin, &mount.name, to),
        None,
    )))
}

/// At PDO's origin: the 403 of a mutating request from another site or a
/// neighbour one, `None` for any other.
pub(super) async fn same_site_refusal(platform: &Platform, request: &Parts) -> Option<Response> {
    let headers = &request.headers;
    let provenance = Provenance {
        method: request.method.as_str(),
        fetch_site: headers.get(SEC_FETCH_SITE).and_then(|v| v.to_str().ok()),
        origin: headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()),
        upgrade: headers.contains_key(header::UPGRADE),
    };
    let mut own = Vec::new();
    if needs_origins(&provenance) {
        own.extend(platform.trusted_origins.iter().cloned());
        own.push(origin_of(&platform.public_url().await));
        if let Some(host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) {
            own.push(format!("http://{host}"));
            own.push(format!("https://{host}"));
        }
    }
    if !refused(&provenance, &own) {
        return None;
    }
    let origin: String = provenance
        .origin
        .unwrap_or("<none>")
        .chars()
        .take(256)
        .collect();
    if provenance.upgrade {
        // The journal line of every refused upgrade (ADR-0083).
        tracing::warn!(
            "WebSocket upgrade refused: {}, 403 (sent from another site), Origin {origin}",
            request.uri.path()
        );
    } else {
        tracing::info!(
            "{} {} refused: sent from another site ({}), Origin {origin}",
            request.method,
            request.uri.path(),
            provenance.fetch_site.unwrap_or("-")
        );
    }
    Some(error(
        StatusCode::FORBIDDEN,
        "a request from another site may not change anything in PDO",
    ))
}

/// Whether the refusal is read by a person: a browser's navigation, or a
/// client asking for HTML. A client of the API keeps its JSON.
fn wants_a_page(headers: &HeaderMap) -> bool {
    headers
        .get(SEC_FETCH_MODE)
        .is_some_and(|mode| mode == "navigate")
        || headers
            .get(header::ACCEPT)
            .and_then(|accept| accept.to_str().ok())
            .is_some_and(|accept| accept.contains("text/html"))
}

fn header_strs<'a>(headers: &'a HeaderMap, name: &HeaderName) -> Vec<&'a str> {
    headers
        .get_all(name)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .collect()
}

/// A 302 to `location`, never cached, setting `cookie` when given.
fn found(location: &str, cookie: Option<&str>) -> Response {
    let mut response = (
        StatusCode::FOUND,
        [
            (header::LOCATION, location.to_string()),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
    )
        .into_response();
    if let Some(cookie) = cookie.and_then(|cookie| cookie.parse().ok()) {
        response.headers_mut().insert(header::SET_COOKIE, cookie);
    }
    response
}
