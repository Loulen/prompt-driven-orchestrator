//! `POST /ext-cli/<id>`: the daemon's side of `pdo ext <id> <args…>` (#33,
//! ADR-0081). The CLI of the core sends the arguments, the standard input and
//! its working directory; the daemon hands them to the extension's `run_cli`
//! with the Actor `identify` established (the agent of the node session the
//! call comes from, the local operator otherwise), and answers what the
//! extension wrote and the code it exits with.
//!
//! Outside the `/ext/<id>` prefix on purpose: everything under it is the
//! extension's own.
//!
//! - `200` `{"code", "stdout", "stderr"}`: the extension answered, whatever
//!   its code;
//! - `404` `{"error": "extension_not_found" | "cli_not_found", "message", "id"}`:
//!   no extension `<id>`, or one without a command line (`pdo ext` exits
//!   [`EXIT_NO_CLI`](pdo_extension_api::EXIT_NO_CLI));
//! - `400` `{"error": "bad_request"}`: a standard input that is not base64,
//!   a file sent that cannot be kept;
//! - `500` `{"error": "extension_failed"}`: the extension panicked.
//!
//! The bytes travel in base64 (standard alphabet, padded): standard input and
//! output are bytes, not text.

use std::panic::{catch_unwind, AssertUnwindSafe};

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use pdo_extension_api::{CliInvocation, CliSpec};
use pdo_kernel::extension_host::Extensions;
use pdo_kernel::sent_files::{self, normalized, SentFile};
use pdo_kernel::Actor;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// One `pdo ext <id> <args…>`, as the CLI sends it.
#[derive(Debug, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ExtensionCliRequest {
    /// The arguments after the id.
    #[serde(default)]
    pub args: Vec<String>,
    /// The standard input, base64; empty when the CLI read none.
    #[serde(default)]
    pub stdin: String,
    /// The caller's working directory.
    #[serde(default)]
    #[ts(optional)]
    pub cwd: Option<String>,
    /// The files the arguments name, sent by a caller whose disk the daemon
    /// does not share (a node on a Runner): each under its absolute path
    /// there. The extension reads them from a copy on the daemon's side.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(skip)]
    pub files: Vec<SentFile>,
}

/// The extension's answer: its exit code, its standard output and error in
/// base64.
#[derive(Debug, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ExtensionCliResponse {
    pub code: u8,
    pub stdout: String,
    pub stderr: String,
}

/// An extension's command line, as `GET /ext` lists it.
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct ExtensionCli {
    /// The one line `pdo ext` shows next to the extension's id.
    pub summary: String,
}

/// What the extension `id` declares about its command line; `None` when it
/// has none, or panics saying so.
pub(crate) fn spec(id: &str, extension: &dyn pdo_extension_api::Extension) -> Option<CliSpec> {
    catch_unwind(AssertUnwindSafe(|| extension.cli())).unwrap_or_else(|_| {
        tracing::warn!("extension `{id}` panicked in cli");
        None
    })
}

/// `POST /ext-cli/<id>`.
pub(crate) async fn run(
    State(extensions): State<Extensions>,
    Path(id): Path<String>,
    Extension(actor): Extension<Actor>,
    Json(request): Json<ExtensionCliRequest>,
) -> Response {
    let Some(extension) = extensions
        .iter()
        .find(|(manifest, _)| manifest.id == id)
        .map(|(_, extension)| extension.clone())
    else {
        let message = format!("no extension `{id}` in this daemon");
        return error(StatusCode::NOT_FOUND, "extension_not_found", message, &id);
    };
    if spec(&id, extension.as_ref()).is_none() {
        let message = format!("extension `{id}` has no command line");
        return error(StatusCode::NOT_FOUND, "cli_not_found", message, &id);
    }
    let stdin = match BASE64.decode(request.stdin.as_bytes()) {
        Ok(stdin) => stdin,
        Err(e) => {
            let message = format!("the standard input is not base64: {e}");
            return error(StatusCode::BAD_REQUEST, "bad_request", message, &id);
        }
    };
    let (mut args, mut cwd) = (request.args, request.cwd);
    // Kept until the extension answered: the copy of the files sent.
    let files = request.files;
    let copy = match tokio::task::spawn_blocking(move || sent_copy(&files)).await {
        Ok(Ok(copy)) => copy,
        Ok(Err(message)) => return error(StatusCode::BAD_REQUEST, "bad_request", message, &id),
        Err(e) => {
            let message = format!("cannot keep the files sent: {e}");
            return error(StatusCode::BAD_REQUEST, "bad_request", message, &id);
        }
    };
    if let Some(copy) = &copy {
        (args, cwd) = copy.rewrite(args, cwd);
    }
    let mut invocation = CliInvocation::new(args, stdin, actor);
    if let Some(cwd) = cwd {
        invocation = invocation.with_cwd(cwd);
    }
    let answer = tokio::task::spawn_blocking(move || {
        let answer = catch_unwind(AssertUnwindSafe(|| extension.run_cli(&invocation)));
        drop(copy);
        answer
    })
    .await;
    match answer {
        Ok(Ok(output)) => Json(ExtensionCliResponse {
            code: output.code,
            stdout: BASE64.encode(&output.stdout),
            stderr: BASE64.encode(&output.stderr),
        })
        .into_response(),
        _ => {
            tracing::error!("extension `{id}` panicked in run_cli");
            let message = format!("extension `{id}` failed to run its command line");
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "extension_failed",
                message,
                &id,
            )
        }
    }
}

/// The files a caller sent, written on the daemon's side under a folder of
/// their own, at their caller's absolute paths: `<copy>/<path>`. Removed
/// when dropped.
struct SentCopy {
    root: tempfile::TempDir,
}

impl SentCopy {
    /// Where the caller's `path` (absolute) is in the copy.
    fn at(&self, path: &std::path::Path) -> std::path::PathBuf {
        let rel = normalized(path);
        let rel = rel.strip_prefix("/").unwrap_or(&rel);
        self.root.path().join(rel)
    }

    /// The arguments and the working directory, moved into the copy: the
    /// working directory (so that a relative argument names the copy), and
    /// every absolute argument naming a file sent. The rest is left alone.
    fn rewrite(&self, args: Vec<String>, cwd: Option<String>) -> (Vec<String>, Option<String>) {
        let args = args
            .into_iter()
            .map(|arg| {
                let path = std::path::Path::new(&arg);
                let copied = self.at(path);
                if path.is_absolute() && copied.is_file() {
                    copied.to_string_lossy().into_owned()
                } else {
                    arg
                }
            })
            .collect();
        let cwd = cwd.map(|cwd| {
            let copied = self.at(std::path::Path::new(&cwd));
            let _ = std::fs::create_dir_all(&copied);
            copied.to_string_lossy().into_owned()
        });
        (args, cwd)
    }
}

/// The copy of `files`, `None` when none was sent; refused when a path is not
/// absolute or the files exceed what a command may send.
fn sent_copy(files: &[SentFile]) -> Result<Option<SentCopy>, String> {
    if files.is_empty() {
        return Ok(None);
    }
    let total = sent_files::total(files);
    if total > sent_files::MAX_SENT_BYTES {
        return Err(sent_files::too_large("the files of this command", total));
    }
    let copy = SentCopy {
        root: tempfile::Builder::new()
            .prefix("pdo-ext-cli-")
            .tempdir()
            .map_err(|e| format!("cannot keep the files sent: {e}"))?,
    };
    for file in files {
        let path = std::path::Path::new(&file.path);
        if !path.is_absolute() {
            return Err(format!(
                "a file sent must be named by its absolute path: `{}`",
                file.path
            ));
        }
        let at = copy.at(path);
        if let Some(parent) = at.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot keep `{}`: {e}", file.path))?;
        }
        std::fs::write(&at, &file.content)
            .map_err(|e| format!("cannot keep `{}`: {e}", file.path))?;
    }
    Ok(Some(copy))
}

fn error(status: StatusCode, slug: &str, message: String, id: &str) -> Response {
    let body = serde_json::json!({ "error": slug, "message": message, "id": id });
    (status, Json(body)).into_response()
}
