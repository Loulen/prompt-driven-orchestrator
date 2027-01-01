//! The HTTP and WebSocket routes of the session context. The composition root
//! merges [`router`] into the daemon's, behind the `identify` middleware that sets
//! the Actor of every request.
//!
//! ROUTER TRAP: a NEW top-level path prefix also needs its entry in the vite dev
//! proxy whitelist (`frontend/vite.config.ts`).

mod agent_input;
mod hosted;
mod native_question;
pub mod origin;
mod pane;
mod reply;
mod sessions;
mod support;
mod terminal;
mod terminal_text;
mod terminal_zoom;
mod wait;
pub mod ws_log;

use std::sync::Arc;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};

use crate::application::ports::RunLookup;
use crate::Session;

pub use agent_input::{TakeInputResponse, WriteInputResponse};
pub use native_question::{NativeAnswer, NativeAnswerRequest, NativeAnswerResponse};
pub use pane::PaneResponse;
pub use reply::ReplyResponse;
pub use sessions::{AttachResponse, ShellResponse};
pub use support::{
    AskSupportRequest, CheckSupportRequest, CheckSupportResponse, CoreSourceRequest,
    CoreSourceResponse, OpenSupportRequest, StillThereView, SupportAgentView, SupportAsideView,
    SupportPhaseView, SupportRefusalView, SupportStatusResponse,
};
pub use terminal_text::TerminalTextResponse;
pub use terminal_zoom::TerminalZoomResponse;

/// The routes of the session context, with their state.
pub fn router(session: Arc<Session>) -> Router {
    Router::new()
        .route("/sessions", get(sessions::status))
        .route(
            "/runs/{run_id}/nodes/{node_id}/wait-user",
            post(wait::declare),
        )
        // CORE-349: the hook after the native question tool lifts the wait.
        .route(
            "/runs/{run_id}/nodes/{node_id}/wait-user/lift",
            post(wait::lift),
        )
        // CORE-364: the harness's turn end declares the wait of an interactive node.
        .route(
            "/runs/{run_id}/nodes/{node_id}/wait-user/turn-ended",
            post(wait::turn_ended),
        )
        // CORE-366: a card of the Mode Conversation answers a native question.
        .route(
            "/runs/{run_id}/nodes/{node_id}/native-question/answer",
            post(native_question::answer),
        )
        .route(
            "/runs/{run_id}/nodes/{node_id}/terminal-text",
            post(terminal_text::send),
        )
        // CORE-365: the Réponse from a node's panel, pasted and submitted.
        .route("/runs/{run_id}/nodes/{node_id}/reply", post(reply::send))
        // CORE-488: the Brouillon of the Mode Chat into and out of the agent's input.
        .route(
            "/runs/{run_id}/nodes/{node_id}/input",
            post(agent_input::write),
        )
        .route(
            "/runs/{run_id}/nodes/{node_id}/input/take",
            post(agent_input::take),
        )
        .route("/runs/{run_id}/nodes/{node_id}/pane", get(pane::read))
        .route("/sessions/{session_id}/pty", get(terminal::pty))
        .route("/sessions/{session_id}/pty/access", get(terminal::access))
        .route("/sessions/{session_id}/attach", post(sessions::attach))
        // ADR-0092: `pdo wait-user` from a Session hébergée.
        .route(
            "/sessions/{session_id}/wait-user",
            post(wait::declare_hosted),
        )
        // The hook after the question tool of a session's harness.
        .route(
            "/sessions/{session_id}/wait-user/lift",
            post(wait::lift_hosted),
        )
        // The turn end of a session's harness.
        .route(
            "/sessions/{session_id}/wait-user/turn-ended",
            post(wait::hosted_turn_ended),
        )
        // CORE-124: the Zoom du terminal, the same on every Poste.
        .route(
            "/sessions/{session_id}/terminal-zoom",
            get(terminal_zoom::read).put(terminal_zoom::set),
        )
        // CORE-125: a Session hébergée by its id, for the detail of a session.
        .route("/sessions/{session_id}/hosted", get(hosted::read))
        .route("/sessions/hosted", get(hosted::read_by_key))
        .route("/sessions/{session_id}/terminate", post(hosted::terminate))
        .route("/sessions/{session_id}/relaunch", post(hosted::relaunch))
        .route("/sessions/{session_id}/config", put(hosted::configure))
        .route("/sessions/{session_id}/events", get(hosted::events))
        .route("/sessions/{session_id}/live", get(hosted::live))
        .route(
            "/sessions/{session_id}/live/{*path}",
            get(hosted::live_artifact),
        )
        .route(
            "/sessions/{run_id}/manager/attach",
            post(sessions::manager_attach),
        )
        .route("/sessions/{run_id}/shell", post(sessions::open_shell))
        // The Agent de support of the caller, one per Actor: no id in the
        // path. `POST` opens it (refused while one lives, unless `replace`),
        // `GET` reads it, `DELETE` closes it, `ask` types a question into it,
        // `keep` answers « Still there? », `source` gives it the core's code at
        // the instance's tag (a clone made at the first demand, then kept).
        .route(
            "/sessions/support",
            get(support::status)
                .post(support::open)
                .delete(support::close),
        )
        .route("/sessions/support/check", post(support::check))
        .route("/sessions/support/ask", post(support::ask))
        .route("/sessions/support/resume", post(support::resume))
        .route("/sessions/support/keep", post(support::keep))
        .route("/sessions/support/source", post(support::source))
        .with_state(session)
}

/// A JSON error body, `{"error": …}`.
fn error(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(serde_json::json!({ "error": message.into() }))).into_response()
}

/// A Run that could not be read, as every Run-scoped route answers it.
fn run_lookup(lookup: RunLookup) -> Response {
    match lookup {
        // Error bodies are JSON, so a front `.catch(() => null)` on
        // `resp.json()` can read the reason instead of swallowing text.
        RunLookup::Storage(e) => error(StatusCode::INTERNAL_SERVER_ERROR, format!("error: {e}")),
        RunLookup::NotFound => error(StatusCode::NOT_FOUND, "run not found"),
    }
}
