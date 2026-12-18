//! `WS /sessions/{session_id}/pty?poste=<id>` — the inline terminal, and
//! `GET /sessions/{session_id}/pty/access`, how its caller may open it.

use std::sync::Arc;
use std::time::Instant;

use super::origin::check_origin;
use super::ws_log;
use crate::adapters::pty::{handle_pty_ws, Connecting};
use crate::application::terminal::Admission;
use crate::domain::shared_terminal::sanitize_poste;
use crate::Session;
use axum::extract::ws::WebSocketUpgrade;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use pdo_kernel::Actor;
use serde::Deserialize;

/// Query string of the PTY upgrade.
#[derive(Debug, Default, Deserialize)]
pub(super) struct PtyQuery {
    /// The browser's poste id (#867). Absent or malformed ⇒ a poste of its own.
    poste: Option<String>,
}

pub(super) async fn pty(
    AxumPath(session_id): AxumPath<String>,
    Query(query): Query<PtyQuery>,
    State(session): State<Arc<Session>>,
    Extension(actor): Extension<Actor>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    let requested = Instant::now();
    let path = format!("/sessions/{session_id}/pty");
    let options = session.options();
    if !check_origin(&headers, options.daemon_port, &options.allowed_ws_origins) {
        // Muted 403s were undiagnosable: once an operator configures a public
        // domain, a typo in PDO_ALLOWED_WS_ORIGINS is the #1 cause of a dead
        // terminal (#564, D8). A warning (not an error): this is nominal
        // protective behaviour, and it is remotely triggerable.
        ws_log::refused(&path, StatusCode::FORBIDDEN, "Origin not allowed", &headers);
        return (StatusCode::FORBIDDEN, "Origin not allowed").into_response();
    }
    // The Garde de pilotage of a Session hébergée first, refused: no
    // terminal at all. Then `session` × `attach` drives the terminal;
    // `session` × `read` alone watches it, read-only.
    let admission = match session.terminals().admit(&actor, &session_id).await {
        Ok(admission) => admission,
        Err(denied) => {
            let refusal = refused(&session_id, denied);
            ws_log::refused(
                &path,
                refusal.status(),
                "pilot guard or read not authorized",
                &headers,
            );
            return refusal;
        }
    };

    let poste = sanitize_poste(query.poste.as_deref());
    ws.on_upgrade(move |socket| {
        handle_pty_ws(
            socket,
            Connecting {
                session_id,
                poste,
                actor,
                admission,
            },
            session,
            requested.elapsed(),
        )
    })
}

/// How the caller may open the terminal of `session_id`, without opening it:
/// `{"access": "drives"}`, `{"access": "read_only", "sentence"}`, or the
/// refusal the PTY upgrade answers (its Phrase de refus). A browser cannot
/// read the status nor the body of a refused WebSocket upgrade: the terminal
/// asks here to say why it stays empty. Allowed on a session with no terminal
/// to open: `404`.
pub(super) async fn access(
    AxumPath(session_id): AxumPath<String>,
    State(session): State<Arc<Session>>,
    Extension(actor): Extension<Actor>,
) -> Response {
    let terminals = session.terminals();
    let admission = terminals.admit(&actor, &session_id).await;
    if admission.is_ok() && !terminals.exists(&session_id) {
        return super::error(StatusCode::NOT_FOUND, no_terminal(&session_id));
    }
    match admission {
        Ok(Admission::Drives) => Json(serde_json::json!({ "access": "drives" })).into_response(),
        Ok(Admission::ReadOnly(sentence)) => Json(serde_json::json!({
            "access": "read_only",
            "sentence": sentence,
        }))
        .into_response(),
        Err(denied) => refused(&session_id, denied),
    }
}

/// A refused terminal: its Phrase de refus (`403`), or, concealed, the answer
/// of a session nobody has (`404`), which says nothing of the session.
fn refused(session_id: &str, denied: pdo_kernel::authorization::Denied) -> Response {
    if denied.is_concealed() {
        return super::error(StatusCode::NOT_FOUND, no_terminal(session_id));
    }
    denied.into_response()
}

/// What the terminal routes answer for a session with no terminal, and for
/// one a concealed refusal hides: the same words, so neither tells which.
pub(super) fn no_terminal(session_id: &str) -> String {
    format!("no terminal session `{session_id}`")
}
