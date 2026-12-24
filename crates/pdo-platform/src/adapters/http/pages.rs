//! `/pages*` — list, mount, unmount, and serve the mounted directories. A
//! mount de port is served at its own origin (`port_proxy`).

use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{Path as AxumPath, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::{Extension, Json};
use pdo_kernel::sent_files::SentFile;
use pdo_kernel::Actor;
use serde::{Deserialize, Serialize};

use super::{error, OriginHint};
use crate::application::mount_page::{MountPageCommand, MountPageError, MountTarget};
use crate::application::read_pages::ReadPageError;
use crate::application::unmount_page::UnmountPageError;
use crate::domain::page_mount::{MountError, PageMount};
use crate::domain::page_validator;
use crate::Platform;

const STORAGE_ERROR: &str = "page mount storage error";
const EVENT_LOG_ERROR: &str = "page mount event log error";

#[derive(Deserialize)]
pub(super) struct CreatePageMountRequest {
    name: String,
    /// The directory to serve, or `port`, never both.
    #[serde(default)]
    directory: Option<PathBuf>,
    /// The port of an app in loopback of the caller's machine (a mount de
    /// port), served at `<name>.<Pages domain>`.
    #[serde(default)]
    port: Option<u16>,
    /// The guide file's text (YAML or JSON), checked before the mount.
    #[serde(default)]
    guide: Option<String>,
    /// The Projet the page goes in; none by default.
    #[serde(default)]
    project_id: Option<String>,
    /// The page's files, from a caller whose disk the daemon does not share
    /// (a node on a Runner): mounted from the daemon's copy of them.
    #[serde(default)]
    files: Option<Vec<SentFile>>,
    /// Take the place of the mount of the same name at once, instead of a
    /// `409`; a name not mounted yet mounts as without it.
    #[serde(default)]
    replace: bool,
}

/// The mount, and the instance's Public URL its links are printed under
/// (always set: the machine's address by default). A mount de port adds its
/// origin and the Pages domain it is under.
#[derive(Serialize)]
struct MountedPage {
    #[serde(flatten)]
    mount: PageMount,
    public_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    origin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pages_domain: Option<String>,
    /// The entry link of a mount de port, `<Public URL>/pages/<name>/open`.
    #[serde(skip_serializing_if = "Option::is_none")]
    entry: Option<String>,
}

/// A mount of the list. A mount de port adds its entry link, its origin, and
/// the provided Runner its app runs on (`None`: the daemon's machine).
#[derive(Serialize)]
struct ListedPage {
    #[serde(flatten)]
    mount: PageMount,
    #[serde(skip_serializing_if = "Option::is_none")]
    entry: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    origin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    runner: Option<String>,
}

/// Whether the app of a mount de port takes a connection, and why not.
#[derive(Serialize)]
struct Answers {
    answers: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
}

/// The link a person opens a mount de port by: through PDO, which gives the
/// ticket. `None` for a mount de répertoire.
fn entry(public_url: &str, mount: &PageMount) -> Option<String> {
    mount
        .port()
        .map(|_| crate::domain::mount_access::open_url(public_url, &mount.name, None))
}

/// What a request asks to serve: a directory or a port, exactly one.
fn target(request: &CreatePageMountRequest) -> Result<MountTarget, &'static str> {
    match (&request.directory, request.port) {
        (Some(directory), None) => Ok(MountTarget::Directory(directory.clone())),
        (None, Some(port)) => Ok(MountTarget::Port(port)),
        (Some(_), Some(_)) => Err("a page mount serves a directory or a port, not both"),
        (None, None) => Err("a page mount needs a directory or a port"),
    }
}

pub(super) async fn list(
    State(platform): State<Arc<Platform>>,
    Extension(actor): Extension<Actor>,
) -> Response {
    match platform.read_pages.list(&actor).await {
        Ok(mounts) => {
            let public_url = platform.public_url().await;
            let domain = platform.pages_domain().await;
            let listed: Vec<ListedPage> = mounts
                .into_iter()
                .map(|mount| {
                    let port = mount.port().is_some();
                    ListedPage {
                        entry: entry(&public_url, &mount),
                        origin: port.then(|| {
                            pdo_kernel::pages_domain::mount_origin(
                                &public_url,
                                &domain,
                                &mount.name,
                            )
                        }),
                        runner: port.then(|| platform.runner_of(&mount)).flatten(),
                        mount,
                    }
                })
                .collect();
            Json(listed).into_response()
        }
        Err(e) => {
            tracing::error!("failed to list page mounts: {e}");
            error(StatusCode::INTERNAL_SERVER_ERROR, STORAGE_ERROR)
        }
    }
}

pub(super) async fn mount(
    State(platform): State<Arc<Platform>>,
    Extension(actor): Extension<Actor>,
    OriginHint(hint): OriginHint,
    Json(request): Json<CreatePageMountRequest>,
) -> Response {
    let target = match target(&request) {
        Ok(target) => target,
        Err(why) => return error(StatusCode::BAD_REQUEST, why),
    };
    let command = MountPageCommand {
        name: request.name,
        target,
        guide: request.guide,
        hint,
        project_id: request.project_id,
        files: request.files,
        replace: request.replace,
    };
    match platform.mount_page.execute(&actor, command).await {
        Ok(mount) => {
            let public_url = platform.public_url().await;
            let (origin, pages_domain) = match mount.port() {
                Some(_) => {
                    let domain = platform.pages_domain().await;
                    let origin =
                        pdo_kernel::pages_domain::mount_origin(&public_url, &domain, &mount.name);
                    (Some(origin), Some(domain))
                }
                None => (None, None),
            };
            let mounted = MountedPage {
                entry: entry(&public_url, &mount),
                mount,
                public_url,
                origin,
                pages_domain,
            };
            (StatusCode::CREATED, Json(mounted)).into_response()
        }
        Err(MountPageError::Refused(denied)) => denied.into_response(),
        Err(MountPageError::SessionRefused(message)) => error(StatusCode::FORBIDDEN, message),
        Err(MountPageError::Invalid(MountError::Invalid(message))) => {
            error(StatusCode::BAD_REQUEST, message)
        }
        Err(MountPageError::Invalid(duplicate @ MountError::Duplicate(_))) => {
            error(StatusCode::CONFLICT, duplicate.to_string())
        }
        Err(MountPageError::Storage(e)) => {
            tracing::error!("failed to create page mount: {e}");
            error(StatusCode::INTERNAL_SERVER_ERROR, STORAGE_ERROR)
        }
        Err(MountPageError::Journal(e)) => {
            tracing::error!("failed to record page mount event: {e}");
            error(StatusCode::INTERNAL_SERVER_ERROR, EVENT_LOG_ERROR)
        }
    }
}

pub(super) async fn unmount(
    State(platform): State<Arc<Platform>>,
    Extension(actor): Extension<Actor>,
    OriginHint(hint): OriginHint,
    AxumPath(name): AxumPath<String>,
) -> Response {
    match platform.unmount_page.execute(&actor, &name, hint).await {
        Ok(mount) => Json(mount).into_response(),
        Err(UnmountPageError::Refused(denied)) => denied.into_response(),
        Err(UnmountPageError::SessionRefused(message)) => error(StatusCode::FORBIDDEN, message),
        Err(UnmountPageError::NotFound(name)) => error(
            StatusCode::NOT_FOUND,
            format!("page mount `{name}` not found"),
        ),
        Err(UnmountPageError::Storage(e)) => {
            tracing::error!("failed to remove page mount: {e}");
            error(StatusCode::INTERNAL_SERVER_ERROR, STORAGE_ERROR)
        }
        Err(UnmountPageError::Journal(e)) => {
            tracing::error!("failed to record page unmount event: {e}");
            error(StatusCode::INTERNAL_SERVER_ERROR, EVENT_LOG_ERROR)
        }
    }
}

/// `/pages/{name}` → `/pages/{name}/`, so the page's relative links resolve.
pub(super) async fn redirect(
    State(platform): State<Arc<Platform>>,
    Extension(actor): Extension<Actor>,
    AxumPath(name): AxumPath<String>,
) -> Response {
    match platform.read_pages.get(&actor, &name).await {
        Ok(Some(_)) => Redirect::permanent(&format!("/pages/{name}/")).into_response(),
        Ok(None) => page_not_found(),
        Err(error) => read_refused(error, "failed to resolve page mount"),
    }
}

/// `GET /pages/{name}/answers`: whether the app of a mount de port takes a
/// connection now, what its tab in PDO polls (a light probe: one connection,
/// closed at once). A mount de répertoire serves its file `answers`.
pub(super) async fn answers(
    State(platform): State<Arc<Platform>>,
    Extension(actor): Extension<Actor>,
    AxumPath(name): AxumPath<String>,
) -> Response {
    let mount = match platform.read_pages.get(&actor, &name).await {
        Ok(Some(mount)) => mount,
        Ok(None) => return page_not_found(),
        Err(error) => return read_refused(error, "failed to read page mount"),
    };
    let Some(port) = mount.port() else {
        return serve(&platform, &actor, &name, "answers").await;
    };
    let answers = match platform.route_port_mount.dial(&mount, port).await {
        Ok(_) => Answers {
            answers: true,
            reason: None,
        },
        Err(e) => Answers {
            answers: false,
            reason: Some(e.reason),
        },
    };
    Json(answers).into_response()
}

pub(super) async fn serve_root(
    State(platform): State<Arc<Platform>>,
    Extension(actor): Extension<Actor>,
    AxumPath(name): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    serve_held(&platform, &actor, &name, "", held(&headers)).await
}

pub(super) async fn serve_file(
    State(platform): State<Arc<Platform>>,
    Extension(actor): Extension<Actor>,
    AxumPath((name, path)): AxumPath<(String, String)>,
    headers: HeaderMap,
) -> Response {
    serve_held(&platform, &actor, &name, &path, held(&headers)).await
}

/// The `If-None-Match` of a request: the versions of the file it holds.
fn held(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
}

pub(super) async fn serve(platform: &Platform, actor: &Actor, name: &str, path: &str) -> Response {
    serve_held(platform, actor, name, path, None).await
}

/// Serve the file `path` of the mount `name`, with its `ETag`: a `304`
/// without body when `held` (`If-None-Match`) names it.
async fn serve_held(
    platform: &Platform,
    actor: &Actor,
    name: &str,
    path: &str,
    held: Option<&str>,
) -> Response {
    match platform.read_pages.file(actor, name, path).await {
        Ok(Some(file)) => {
            let etag = page_validator::etag(&file.contents);
            if held.is_some_and(|held| page_validator::not_modified(held, &etag)) {
                return (StatusCode::NOT_MODIFIED, [(header::ETAG, etag)]).into_response();
            }
            let mime = mime_guess::from_path(&file.mime_path).first_or_octet_stream();
            (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, mime.as_ref().to_string()),
                    (header::ETAG, etag),
                ],
                file.contents,
            )
                .into_response()
        }
        Ok(None) => page_not_found(),
        Err(error) => read_refused(error, "failed to serve mounted page"),
    }
}

/// The answer to a page read that failed: the refusal, or a storage error.
fn read_refused(error: ReadPageError, context: &str) -> Response {
    match error {
        ReadPageError::Refused(denied) => denied.into_response(),
        ReadPageError::Storage(e) => {
            tracing::error!("{context}: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

fn page_not_found() -> Response {
    (
        StatusCode::NOT_FOUND,
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        "page not found",
    )
        .into_response()
}
