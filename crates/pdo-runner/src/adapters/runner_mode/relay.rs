//! The daemon's API on the Runner's loopback: every call an agent makes
//! (`pdo complete`, `pdo wait-user`, `pdo ext …`) is relayed to the daemon
//! as an [`AgentCall`] and answered with its [`AgentReply`], status, headers
//! and body untouched — so the exit codes of the CLI are the daemon's.
//!
//! A completion (`POST /runs/{run}/nodes/{node}/done`) is more than a call:
//! it travels as a reliable `CompletionRequested`, with the node's outputs
//! (one too large to ship, or past what one message carries with the
//! others, replaced by its `.not-shipped.md` note, ADR-0114 §29), kept in
//! the Runner's outbox until the daemon applied it. One asked while the
//! link is down is applied once it is back; the agent, after
//! [`RunnerModeOptions::completion_wait`](super::RunnerModeOptions), is told
//! so (`202`).

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use axum::body::{to_bytes, Body};
use axum::http::{HeaderName, HeaderValue, Request, Response, StatusCode};
use pdo_session::domain::names::{session_run_of, HOSTED_NODE};
use tracing::{info, warn};

use super::{sent, RunnerSide};
use crate::adapters::files;
use crate::domain::contract::wire::{check_message, FrameTooLarge, MAX_MESSAGE_BYTES};
use crate::domain::contract::{AgentCall, AgentReply, FromRunner, RunnerEvent};
use crate::domain::seed_batches::megabytes;

/// The largest body an agent's call may carry through the relay.
const MAX_BODY: usize = 256 * 1024 * 1024;

/// How long a plain call waits for the daemon.
const CALL_WAIT: Duration = Duration::from_secs(300);

pub(super) async fn serve(side: Arc<RunnerSide>, listener: tokio::net::TcpListener) {
    let app = axum::Router::new().fallback(move |request: Request<Body>| {
        let side = side.clone();
        async move { relay(side, request).await }
    });
    if let Err(e) = axum::serve(listener, app).await {
        warn!("the agent API relay stopped: {e}");
    }
}

async fn relay(side: Arc<RunnerSide>, request: Request<Body>) -> Response<Body> {
    let (parts, body) = request.into_parts();
    let body = match to_bytes(body, MAX_BODY).await {
        Ok(b) => b.to_vec(),
        Err(e) => return plain(StatusCode::BAD_REQUEST, &format!("unreadable body: {e}")),
    };
    let path_and_query = parts
        .uri
        .path_and_query()
        .map(|p| p.to_string())
        .unwrap_or_else(|| parts.uri.path().to_string());
    // The daemon does not share this disk: the files the call names go with it.
    let (joined, body) = {
        let (method, path) = (parts.method.to_string(), path_and_query.clone());
        // Up to 50 MB read from the disk: off the runtime's workers.
        match tokio::task::spawn_blocking(move || (sent::join_files(&method, &path, &body), body))
            .await
        {
            Ok(joined) => joined,
            Err(e) => {
                return plain(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("the files of the call could not be read: {e}"),
                )
            }
        }
    };
    let body = match joined {
        sent::Joined::Unchanged => body,
        sent::Joined::Body(joined) => joined,
        sent::Joined::TooLarge(message) => {
            warn!(
                "{} {path_and_query}: call not relayed: {message}",
                parts.method
            );
            return too_large(&files_too_large(&message));
        }
    };
    let id = side.next_call.fetch_add(1, Ordering::Relaxed);
    let call = AgentCall {
        id,
        method: parts.method.to_string(),
        path: path_and_query,
        headers: parts
            .headers
            .iter()
            .filter(|(name, _)| *name != axum::http::header::HOST)
            .filter_map(|(name, value)| {
                value
                    .to_str()
                    .ok()
                    .map(|v| (name.as_str().to_string(), v.to_string()))
            })
            .collect(),
        body,
    };
    let (tx, rx) = tokio::sync::oneshot::channel();
    side.calls
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(id, tx);

    let completion = completion_of(&call.method, &call.path);
    let iter = iteration_of(&call.body);
    // A turn end (its wait, its auto-completion) is read by the daemon in its
    // mirror: what the transcript gained goes before the call (CORE-532).
    if let Some((run_id, node_id)) = completion
        .clone()
        .or_else(|| turn_end_of(&call.method, &call.path))
    {
        let side = side.clone();
        let _ = tokio::task::spawn_blocking(move || {
            side.transcripts
                .flush(&side.home, (&run_id, &node_id), &|m| side.send(m))
        })
        .await;
    }
    // The sessions a completion untracked: tracked again if it is refused.
    let mut untracked: Vec<(String, crate::domain::contract::AttemptKey)> = Vec::new();
    let wait = match &completion {
        Some((run_id, node_id)) => {
            let key = side
                .launched
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .target(run_id, node_id, iter);
            match key {
                Some(key) => {
                    // No live report crosses the completion: one read before
                    // leaves before it, none leaves after (it carries the
                    // whole iteration, `live/` included).
                    let gate = side.live_gate.lock().unwrap_or_else(|e| e.into_inner());
                    let outputs = side
                        .run(run_id)
                        .map(|run| {
                            let worktree =
                                crate::domain::placement::run_tree_at(&run.workspace_root, run_id);
                            let dir = worktree
                                .join(".pdo")
                                .join("artifacts")
                                .join(node_id)
                                .join(format!("iter-{}", key.iter));
                            files::shipped_in_one_message(&run.workspace_root, &dir, Vec::new()).0
                        })
                        .unwrap_or_default();
                    let shipped = outputs.len();
                    let event = RunnerEvent::CompletionRequested {
                        key: key.clone(),
                        call: Some(call),
                        files: outputs,
                    };
                    // Kept until applied, sent again at each opening: one
                    // past what the link carries never leaves (its call's
                    // body; its files are within their budget).
                    if let Err(refused) = check_message(&event) {
                        drop(gate);
                        forget_call(&side, id);
                        warn!("{key}: completion not relayed: {refused}");
                        return too_large(&refused.to_string());
                    }
                    info!("{key}: completion asked, relayed with {shipped} file(s)");
                    // The session may end once its agent asked to complete
                    // (a script exits): that end is no death.
                    untracked = side
                        .untrack_key(&key)
                        .into_iter()
                        .map(|session| (session, key.clone()))
                        .collect();
                    side.embedded.emit(event);
                    drop(gate);
                    side.options.completion_wait
                }
                None => {
                    // A node this Runner never launched: an ordinary call.
                    if let Some(refused) = send_call(&side, call) {
                        return refused;
                    }
                    CALL_WAIT
                }
            }
        }
        None => {
            if let Some(refused) = send_call(&side, call) {
                return refused;
            }
            CALL_WAIT
        }
    };

    match tokio::time::timeout(wait, rx).await {
        Ok(Ok(reply)) => {
            // A refused completion leaves the agent at work: its death is
            // told again.
            if !(200..300).contains(&reply.status) {
                for (session, key) in &untracked {
                    side.track(session, key);
                }
            }
            response(reply)
        }
        _ => {
            forget_call(&side, id);
            if completion.is_some() {
                json(
                    StatusCode::ACCEPTED,
                    r#"{"ok":true,"accepted":true,"message":"accepted, applied when the link is back"}"#,
                )
            } else {
                plain(
                    StatusCode::GATEWAY_TIMEOUT,
                    "the daemon did not answer through the Runner's link",
                )
            }
        }
    }
}

/// The `(run, node)` a completion call is about.
fn completion_of(method: &str, path: &str) -> Option<(String, String)> {
    if method != "POST" {
        return None;
    }
    let path = path.split('?').next()?;
    let rest = path.strip_prefix("/runs/")?;
    let mut parts = rest.split('/');
    let run = parts.next()?;
    (parts.next()? == "nodes").then_some(())?;
    let node = parts.next()?;
    (parts.next()? == "done" && parts.next().is_none()).then_some(())?;
    Some((run.to_string(), node.to_string()))
}

/// The Run and node of an agent's turn-end call, its harness's hook: `POST
/// /runs/{run}/nodes/{node}/wait-user/turn-ended`, or, from the session of an
/// extension, `POST /sessions/{session}/wait-user/turn-ended`.
fn turn_end_of(method: &str, path: &str) -> Option<(String, String)> {
    if method != "POST" {
        return None;
    }
    let path = path.split('?').next()?;
    if let Some(rest) = path.strip_prefix("/sessions/") {
        let run = session_run_of(rest.strip_suffix("/wait-user/turn-ended")?)?;
        return Some((run, HOSTED_NODE.to_string()));
    }
    let rest = path.strip_prefix("/runs/")?;
    let mut parts = rest.split('/');
    let run = parts.next()?;
    (parts.next()? == "nodes").then_some(())?;
    let node = parts.next()?;
    (parts.next()? == "wait-user" && parts.next()? == "turn-ended" && parts.next().is_none())
        .then_some(())?;
    Some((run.to_string(), node.to_string()))
}

/// The iteration a completion names (`pdo complete` sends `PDO_NODE_ITER`):
/// `None` for a body that names none.
fn iteration_of(body: &[u8]) -> Option<i64> {
    serde_json::from_slice::<serde_json::Value>(body)
        .ok()?
        .get("iter")?
        .as_i64()
}

fn response(reply: AgentReply) -> Response<Body> {
    let mut response = Response::new(Body::from(reply.body));
    *response.status_mut() = StatusCode::from_u16(reply.status).unwrap_or(StatusCode::BAD_GATEWAY);
    for (name, value) in reply.headers {
        if let (Ok(name), Ok(value)) = (
            HeaderName::try_from(name.as_str()),
            HeaderValue::from_str(&value),
        ) {
            if name == axum::http::header::CONTENT_LENGTH
                || name == axum::http::header::TRANSFER_ENCODING
            {
                continue;
            }
            response.headers_mut().append(name, value);
        }
    }
    response
}

/// Send `call` to the daemon; `Some` answer the agent reads at once when it
/// did not leave: too large for the link (`413`), or the link down (`503`).
fn send_call(side: &RunnerSide, call: AgentCall) -> Option<Response<Body>> {
    let id = call.id;
    let what = format!("{} {}", call.method, call.path);
    let message = FromRunner::AgentCall(call);
    if let Err(refused) = check_message(&message) {
        forget_call(side, id);
        warn!("{what}: call not relayed: {refused}");
        return Some(too_large(&call_too_large(&refused)));
    }
    if !side.send(&message) {
        forget_call(side, id);
        return Some(plain(
            StatusCode::SERVICE_UNAVAILABLE,
            "the Runner's link to the daemon is down",
        ));
    }
    None
}

/// The call `id` no longer waits for the daemon's reply.
fn forget_call(side: &RunnerSide, id: u64) {
    side.calls
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&id);
}

/// What the agent reads when its call is over what the link carries: how
/// much crosses, and what to do.
fn call_too_large(refused: &FrameTooLarge) -> String {
    format!(
        "this command sends {} to PDO once encoded, more than the {}",
        megabytes(refused.len),
        what_crosses(refused.limit)
    )
}

/// What the agent reads when the files its call names are over the cap of a
/// command (`refusal`): that cap is not the one that holds on a Runner, so
/// the sentence says the one that does, for a second try to pass.
fn files_too_large(refusal: &str) -> String {
    format!(
        "{refusal}, and the link sends less: the {}",
        what_crosses(MAX_MESSAGE_BYTES)
    )
}

/// The cap of a message on the link (`limit`), in the files it carries, and
/// what to do. A call's files cross in base64 twice (in its body, then the
/// body in the frame), so about 9/16 of the frame are files.
fn what_crosses(limit: u64) -> String {
    format!(
        "{} a Runner sends at once (about {} of files): send fewer or smaller files per \
         command, for example split the page into several mounts",
        megabytes(limit),
        megabytes(limit / 16 * 9)
    )
}

/// The answer to a call whose message, or the files it names, the link does
/// not carry: what the agent reads, with the CLI's exit code for it.
fn too_large(message: &str) -> Response<Body> {
    let body = serde_json::json!({ "error": "too_large", "message": message });
    let mut response = Response::new(Body::from(body.to_string()));
    *response.status_mut() = StatusCode::PAYLOAD_TOO_LARGE;
    response.headers_mut().insert(
        axum::http::header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    response
}

fn plain(status: StatusCode, message: &str) -> Response<Body> {
    let mut response = Response::new(Body::from(message.to_string()));
    *response.status_mut() = status;
    response
}

fn json(status: StatusCode, body: &'static str) -> Response<Body> {
    let mut response = Response::new(Body::from(body));
    *response.status_mut() = status;
    response.headers_mut().insert(
        axum::http::header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_post_of_done_is_a_completion() {
        assert_eq!(
            completion_of("POST", "/runs/r-1/nodes/n/done?x=1"),
            Some(("r-1".into(), "n".into()))
        );
        assert_eq!(completion_of("GET", "/runs/r/nodes/n/done"), None);
        assert_eq!(completion_of("POST", "/runs/r/nodes/n/fail"), None);
        assert_eq!(completion_of("POST", "/runs/r/nodes/n/done/x"), None);
    }

    #[test]
    fn only_a_post_of_wait_user_turn_ended_is_a_turn_end() {
        assert_eq!(
            turn_end_of("POST", "/runs/r-1/nodes/n/wait-user/turn-ended?x=1"),
            Some(("r-1".into(), "n".into()))
        );
        assert_eq!(
            turn_end_of("GET", "/runs/r/nodes/n/wait-user/turn-ended"),
            None
        );
        assert_eq!(turn_end_of("POST", "/runs/r/nodes/n/wait-user"), None);
        assert_eq!(turn_end_of("POST", "/runs/r/nodes/n/wait-user/lift"), None);
        assert_eq!(
            turn_end_of("POST", "/runs/r/nodes/n/wait-user/turn-ended/x"),
            None
        );
    }

    #[test]
    fn the_turn_end_of_a_session_is_the_one_of_the_node_of_its_run() {
        let session =
            pdo_session::domain::names::session_run_session_name("20261231-080127-5eb8cac");
        let ended = format!("/sessions/{session}/wait-user/turn-ended");
        assert_eq!(
            turn_end_of("POST", &ended),
            Some(("20261231-080127-5eb8cac".into(), HOSTED_NODE.into()))
        );
        assert_eq!(turn_end_of("GET", &ended), None);
        for other in [
            format!("/sessions/{session}/wait-user"),
            format!("/sessions/{session}/wait-user/lift"),
            format!("{ended}/x"),
            "/sessions/support/wait-user/turn-ended".to_string(),
        ] {
            assert_eq!(turn_end_of("POST", &other), None, "{other}");
        }
    }

    #[test]
    fn a_completion_names_its_iteration_when_its_body_does() {
        assert_eq!(iteration_of(br#"{"iter":2,"auto":false}"#), Some(2));
        assert_eq!(iteration_of(br#"{"auto":true}"#), None);
        assert_eq!(iteration_of(b""), None);
    }

    #[test]
    fn a_call_over_the_link_says_how_much_crosses_and_what_to_do() {
        let message = call_too_large(&FrameTooLarge {
            len: 35_556_061,
            limit: 16_711_680,
        });
        assert!(message.contains("sends 33.9 MB"), "{message}");
        assert!(message.contains("more than the 15.9 MB"), "{message}");
        assert!(message.contains("about 9.0 MB of files"), "{message}");
        assert!(message.contains("split the page"), "{message}");
    }

    #[test]
    fn files_over_the_cap_of_a_command_say_the_cap_of_the_link_too() {
        let message =
            files_too_large("`site/` holds 57.2 MB, more than the 50 MB a command can send");
        assert!(message.starts_with("`site/` holds 57.2 MB"), "{message}");
        assert!(message.contains("about 9.0 MB of files"), "{message}");
        assert!(message.contains("split the page"), "{message}");
    }
}
