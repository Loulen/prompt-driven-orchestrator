//! The run context's CLI. The agent's (`pdo complete`, `fail`, `skip`,
//! `wait-user`, `run wait`) is a node session's way to the daemon: every call
//! carries the session headers, so `identify` names the caller as the node's
//! Agent (`Actor::Agent`). `pdo run create` creates a Run (a child of the
//! node's Run when called from a session, ADR-0064), `pdo run status` reads one
//! Run in a line, `pdo reap` reclaims the disk of old terminal Runs, `pdo disk`
//! reads the Santé du disque, `pdo starter-pipelines setup` starts the Run
//! d'initialisation. `pdo secret` gives, names and uses the Secrets confiés
//! of a Run ([`SecretAction`]). The
//! operator's gestures on a Run (`pdo run cancel|retry|reopen|archive|…`,
//! [`RunGesture`]) and on a node (`pdo node`, [`NodeAction`]) are thin clients
//! of the shared one (`pdo_platform::adapters::cli::daemon`).

mod complete;
mod disk;
mod node;
mod node_answer;
mod node_read;
mod node_session;
mod reap;
mod run_action;
mod run_answer;
mod run_archive;
mod run_create;
mod run_create_wait;
mod run_created;
mod run_gesture;
mod run_list;
mod run_pipeline_cli;
mod run_read;
mod run_render;
mod run_repos;
mod run_status;
mod secret;
mod secret_request;
mod silent_terminal;
mod starter_pipelines;
mod upload;
mod verdict_text;
mod wait;

use anyhow::{Context, Result};

use pdo_kernel::actor::{SESSION_NODE_HEADER, SESSION_RUN_HEADER};

pub use complete::run_complete;
pub use disk::run_disk;
pub use node::{run_node, NodeAction};
pub use reap::run_reap;
pub use run_action::RunAction;
pub use run_create::{run_create_exit, run_run_create, RunRefused, EXIT_RUN_REFUSED};
pub use run_gesture::{run_run_gesture, RunGesture};
pub use run_list::run_run_list;
pub use run_read::{run_run_read, RunRead};
pub use run_status::{run_run_status, RunStatusLine, EXIT_RUN_NOT_FOUND};
pub use secret::{run_secret, SecretAction, WithSecret};
pub use starter_pipelines::{run_starter_pipelines, StarterPipelinesAction};
pub use wait::{
    hook_banner_from_stdin, run_run_wait, run_wait_user, run_wait_user_lift,
    run_wait_user_turn_ended, EXIT_WAIT_TIMEOUT,
};

pub fn cli_daemon_url() -> String {
    std::env::var("PDO_DAEMON_URL")
        .unwrap_or_else(|_| pdo_kernel::env::DEFAULT_DAEMON_URL.to_string())
}

pub fn cli_run_id() -> Result<String> {
    std::env::var("PDO_RUN_ID")
        .context("PDO_RUN_ID not set — this command must be run inside a PDO NodeRun session")
}

pub fn cli_node_id() -> Result<String> {
    std::env::var("PDO_NODE_ID")
        .context("PDO_NODE_ID not set — this command must be run inside a PDO NodeRun session")
}

pub fn cli_node_iter() -> i64 {
    std::env::var("PDO_NODE_ITER")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1)
}

/// Exit code of `pdo complete` when the completion was **refused and the node is
/// still yours** (ADR-0035 §4): fix the artefacts and call it again. Nothing
/// terminal is recorded, so `pdo fail` would be wrong.
pub const EXIT_REFUSED_RECOVERABLE: u8 = 3;

/// Exit code of `pdo complete` when the completion was **refused and the runtime
/// has already ruled** (ADR-0035 §4). The daemon appended the terminal event
/// itself; `pdo fail` would double it: on a Run parked rather than ended,
/// `RunFailed` would land with a false reason. Read by a `||` in a `script` node's bash
/// tail (`pdo_session::domain::launch::build_script_tail`).
pub const EXIT_REFUSED_TERMINAL: u8 = 4;

/// `pdo fail` — the node's agent gives up on this iteration.
///
/// Exit codes: `0` recorded, or nothing to change · `4` refused because the
/// node is `waiting` for a session slot (CORE-527: nothing recorded, this
/// session no longer holds it) · `1` any other refusal or breakdown.
pub fn run_fail(reason: String) -> std::process::ExitCode {
    post_agent_verdict(
        "fail",
        &reason,
        |client, url, rid, nid| client.post(format!("{url}/runs/{rid}/nodes/{nid}/fail")),
        |nid| format!("Node {nid} marked failed."),
    )
}

/// Graceful no-op: mark the current node done-but-skipped and end the run as
/// `skipped` rather than `failed`. Short-circuits downstream (the run reaches no
/// `end` node) so a fired-into-an-empty-pool run stays out of the failure signal.
///
/// Exit codes as [`run_fail`].
pub fn run_skip(reason: String) -> std::process::ExitCode {
    post_agent_verdict(
        "skip",
        &reason,
        |client, url, rid, nid| client.post(format!("{url}/runs/{rid}/nodes/{nid}/skip")),
        |nid| format!("Node {nid} skipped (graceful no-op); run marked skipped."),
    )
}

/// The `POST` of `pdo fail` or `pdo skip` (`command`), which `route` aims at
/// its endpoint, sent with the session headers: prints the outcome and returns
/// its exit code.
fn post_agent_verdict(
    command: &str,
    reason: &str,
    route: impl FnOnce(
        &reqwest::blocking::Client,
        &str,
        &str,
        &str,
    ) -> reqwest::blocking::RequestBuilder,
    granted: impl FnOnce(&str) -> String,
) -> std::process::ExitCode {
    let breakdown = |detail: String| {
        eprintln!("Error: {detail}");
        std::process::ExitCode::FAILURE
    };
    let (rid, nid) = match (cli_run_id(), cli_node_id()) {
        (Ok(rid), Ok(nid)) => (rid, nid),
        (Err(e), _) | (_, Err(e)) => return breakdown(format!("{e:#}")),
    };
    let client = reqwest::blocking::Client::builder()
        .default_headers(pdo_kernel::env::cli_headers())
        .build()
        .unwrap_or_default();
    let resp = match route(&client, &cli_daemon_url(), &rid, &nid)
        .header(SESSION_RUN_HEADER, &rid)
        .header(SESSION_NODE_HEADER, &nid)
        .json(&serde_json::json!({ "reason": reason, "iter": cli_node_iter() }))
        .send()
    {
        Ok(r) => r,
        Err(e) => return breakdown(format!("failed to reach daemon: {e}")),
    };
    let status = resp.status();
    let raw = resp.text().unwrap_or_default();
    let body: serde_json::Value = serde_json::from_str(&raw).unwrap_or(serde_json::Value::Null);
    if status.is_success() {
        let text = verdict_text::noop_text(command, &nid, &body).unwrap_or_else(|| granted(&nid));
        eprintln!("{text}");
        return std::process::ExitCode::SUCCESS;
    }
    if let Some(text) = verdict_text::agent_verdict_refusal_text(command, &body) {
        eprintln!("{text}");
        return std::process::ExitCode::from(EXIT_REFUSED_TERMINAL);
    }
    breakdown(format!("daemon returned {status}: {raw}"))
}

/// The Session hébergée this CLI process runs in (ADR-0092): a
/// `PDO_SESSION_ID` that names one, outside any node session.
pub fn hosted_session_claim() -> Option<String> {
    if session_env_claim().is_some() {
        return None;
    }
    let id = std::env::var("PDO_SESSION_ID").ok()?.trim().to_string();
    id.starts_with(pdo_session::domain::names::HOSTED_SESSION_PREFIX)
        .then_some(id)
}

/// `pdo complete`, `fail` or `skip` (`command`) from a Session hébergée: a
/// refusal that says why, with the exit code of a refusal that leaves the
/// turn to the caller (`3`). `None` outside a Session hébergée.
pub fn refused_in_hosted_session(command: &str) -> Option<std::process::ExitCode> {
    let id = hosted_session_claim()?;
    eprintln!(
        "pdo {command} REFUSED — hosted_session: {id} is a hosted session, outside any Run. \
         It is never completed, failed or skipped: it ends when someone terminates it.\n\
         Nothing changed; the session goes on."
    );
    Some(std::process::ExitCode::from(EXIT_REFUSED_RECOVERABLE))
}

/// The session identity this CLI process carries via the `PDO_RUN_ID` /
/// `PDO_NODE_ID` env vars every node session is wrapped with
/// (`pdo_session::domain::launch::wrap_with_env`). Only a non-empty PAIR is a claim —
/// a lone var means out of session (mirror of the daemon's
/// `session_claim_from_headers`): the created Run is then a root.
pub fn session_env_claim() -> Option<(String, String)> {
    let clean = |v: Result<String, std::env::VarError>| {
        v.ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    };
    let run_id = clean(std::env::var("PDO_RUN_ID"))?;
    let node_id = clean(std::env::var("PDO_NODE_ID"))?;
    Some((run_id, node_id))
}
