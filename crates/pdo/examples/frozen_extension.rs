//! A frozen extension, played (CORE-458): the extension of a given Version de
//! contrat, kept as it was built under `tests/frozen/contract-<N>/`, replayed
//! by the core's suite so a change that breaks it fails the suite.
//!
//! It is a bare speaker of the Canal d'extension: the standard library,
//! `axum` and `serde_json`, **no type of `pdo-extension-api`**. It serves the
//! recorded handshake, answers each hook with its recorded answer after
//! checking the daemon's request still carries the fields the extension reads,
//! calls the Host with the recorded calls, and serves its recorded bundle.
//! Having none of the core's types, it cannot be absorbed by a rename.
//!
//! `FROZEN_DIR` names the folder. Its routes, under `/ext/frozen/`:
//!
//! - `GET /seen`: what the daemon sent it, as `[{"hook": …, "request": …,
//!   "missing": [the pointers it reads that the request no longer carries]}]`,
//!   and the Host calls that failed;
//! - `GET /host`: makes every recorded Host call and answers
//!   `[{"name": …, "status": …, "answer": …, "missing": […]}]`;
//! - `GET /ui.js`: the recorded bundle.
//!
//! Besides the channel's own paths, this file is also a reading of the
//! protocol short enough to write an extension without the kit.
#![allow(dead_code)]

use std::io::{Read, Write};
use std::os::fd::FromRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::{Arc, Mutex};

use axum::extract::{Path, Request, State};
use axum::http::{HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};

const SECRET_HEADER: &str = "x-pdo-extension-secret";

#[derive(Clone)]
struct Frozen {
    fixture: Arc<Value>,
    bundle: Arc<String>,
    secret: Arc<String>,
    host_socket: Arc<Option<String>>,
    seen: Arc<Mutex<Vec<Value>>>,
}

fn missing(value: &Value, reads: &Value) -> Vec<String> {
    reads
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p.as_str())
        .filter(|pointer| value.pointer(pointer).is_none())
        .map(str::to_string)
        .collect()
}

async fn handshake(State(f): State<Frozen>) -> Json<Value> {
    Json(f.fixture["handshake"].clone())
}

async fn start() -> StatusCode {
    StatusCode::OK
}

async fn hook(
    State(f): State<Frozen>,
    Path(name): Path<String>,
    Json(request): Json<Value>,
) -> Response {
    let Some(recorded) = f.fixture["hooks"].get(&name) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    f.seen.lock().unwrap().push(json!({
        "hook": name,
        "request": request,
        "missing": missing(&request, &recorded["reads"]),
    }));
    Json(recorded["answer"].clone()).into_response()
}

async fn seen(State(f): State<Frozen>) -> Json<Value> {
    Json(Value::Array(f.seen.lock().unwrap().clone()))
}

async fn bundle(State(f): State<Frozen>) -> Response {
    (
        [("content-type", "text/javascript")],
        f.bundle.as_str().to_string(),
    )
        .into_response()
}

/// One `POST /host/call` over the host socket, as a bare HTTP/1.1 client.
fn host_call(socket: &str, secret: &str, body: &Value) -> std::io::Result<(u16, Value)> {
    let body = body.to_string();
    let mut stream = UnixStream::connect(socket)?;
    write!(
        stream,
        "POST /host/call HTTP/1.1\r\nhost: pdo\r\n{SECRET_HEADER}: {secret}\r\n\
         content-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    )?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw)?;
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap_or(0);
    let head = String::from_utf8_lossy(&raw[..split]).to_ascii_lowercase();
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let mut rest = &raw[(split + 4).min(raw.len())..];
    let mut payload = Vec::new();
    if head.contains("transfer-encoding: chunked") {
        while let Some(eol) = rest.windows(2).position(|w| w == b"\r\n") {
            let size =
                usize::from_str_radix(std::str::from_utf8(&rest[..eol]).unwrap_or("0").trim(), 16)
                    .unwrap_or(0);
            rest = &rest[eol + 2..];
            if size == 0 || rest.len() < size {
                break;
            }
            payload.extend_from_slice(&rest[..size]);
            rest = rest.get(size + 2..).unwrap_or(&[]);
        }
    } else {
        payload.extend_from_slice(rest);
    }
    Ok((
        status,
        serde_json::from_slice(&payload).unwrap_or(Value::Null),
    ))
}

async fn host(State(f): State<Frozen>) -> Json<Value> {
    let socket = f.host_socket.as_ref().clone();
    let calls = f.fixture["host_calls"].clone();
    let secret = f.secret.as_str().to_string();
    let answers = tokio::task::spawn_blocking(move || {
        calls
            .as_array()
            .into_iter()
            .flatten()
            .map(|recorded| {
                let (status, answer) = match &socket {
                    Some(socket) => {
                        host_call(socket, &secret, &recorded["call"]).unwrap_or((0, Value::Null))
                    }
                    None => (0, Value::Null),
                };
                json!({
                    "name": recorded["name"],
                    "status": status,
                    "answer": answer,
                    "missing": missing(&answer, &recorded["answer_reads"]),
                })
            })
            .collect::<Vec<_>>()
    })
    .await
    .unwrap_or_default();
    Json(Value::Array(answers))
}

async fn guard(State(f): State<Frozen>, request: Request, next: Next) -> Response {
    let presented = request
        .headers()
        .get(SECRET_HEADER)
        .and_then(|v: &HeaderValue| v.to_str().ok());
    if presented != Some(f.secret.as_str()) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    next.run(request).await
}

fn main() {
    let secret = std::env::var("PDO_EXTENSION_SECRET").expect("started by a PDO daemon");
    let dir = std::path::PathBuf::from(std::env::var("FROZEN_DIR").expect("FROZEN_DIR"));
    let fixture: Value =
        serde_json::from_slice(&std::fs::read(dir.join("extension.json")).unwrap()).unwrap();
    let state = Frozen {
        fixture: Arc::new(fixture),
        bundle: Arc::new(std::fs::read_to_string(dir.join("ui.js")).unwrap()),
        secret: Arc::new(secret),
        host_socket: Arc::new(std::env::var("PDO_EXTENSION_HOST_SOCKET").ok()),
        seen: Arc::default(),
    };
    // The daemon holds the write end of our standard input: leave with it.
    std::thread::spawn(|| {
        let mut buf = [0u8; 64];
        while matches!(std::io::stdin().read(&mut buf), Ok(n) if n > 0) {}
        std::process::exit(0);
    });
    let app = Router::new()
        .route("/_pdo/handshake", get(handshake))
        .route("/_pdo/start", post(start))
        .route("/_pdo/hook/{name}", post(hook))
        .route("/seen", get(seen))
        .route("/host", get(host))
        .route("/ui.js", get(bundle))
        .fallback(|| async { (StatusCode::NOT_FOUND, [("x-pdo-no-route", "1")]) })
        .layer(middleware::from_fn_with_state(state.clone(), guard))
        .with_state(state);
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async move {
        // SAFETY: the daemon starts this process with its listening socket on descriptor 3.
        let listener = unsafe { UnixListener::from_raw_fd(3) };
        listener.set_nonblocking(true).unwrap();
        let listener = tokio::net::UnixListener::from_std(listener).unwrap();
        axum::serve(listener, app).await.unwrap();
    });
}
