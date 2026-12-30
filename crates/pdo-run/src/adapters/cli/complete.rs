//! `pdo complete`: the completion of a node iteration, and the exit code its
//! verdict maps to. The texts are [`super::verdict_text`]'s.

use pdo_kernel::actor::{SESSION_NODE_HEADER, SESSION_RUN_HEADER};

use super::verdict_text::{complete_refusal_text, noop_text, DELIVERY_FAILED};
use super::*;

/// `pdo complete` — signal that this node iteration is done.
///
/// Returns an [`ExitCode`](std::process::ExitCode) rather than a `Result` because
/// this subcommand has a **public exit-code contract** (ADR-0035 §4): `0` granted
/// or legal duplicate · `3` refused, still your turn · `4` refused, the runtime
/// already ruled · `1` breakdown. Those codes live in pipeline authors' bash, so
/// they are as much an API as the wire shape.
///
/// Don't reach for `std::process::exit`: it skips the `reqwest` client's
/// destructors and breaks the symmetry with the other subcommands.
pub fn run_complete(auto: bool) -> std::process::ExitCode {
    if let Some(refused) = refused_in_hosted_session("complete") {
        return refused;
    }
    let rid = match cli_run_id() {
        Ok(v) => v,
        Err(e) => return complete_breakdown(&format!("{e:#}")),
    };
    let nid = match cli_node_id() {
        Ok(v) => v,
        Err(e) => return complete_breakdown(&format!("{e:#}")),
    };
    let url = cli_daemon_url();
    let iter = cli_node_iter();

    let endpoint = format!("{url}/runs/{rid}/nodes/{nid}/done");
    // No overall timeout: a completion lasts as long as the daemon's work on it
    // (on a Runner, its outputs cross the link first). An unreachable daemon
    // still fails at once.
    let client = reqwest::blocking::Client::builder()
        .default_headers(pdo_kernel::env::cli_headers())
        .connect_timeout(std::time::Duration::from_secs(10))
        .timeout(None::<std::time::Duration>)
        .build()
        .unwrap_or_default();
    // The session headers identify the caller as this node's Agent (#915).
    let resp = match client
        .post(&endpoint)
        .header(SESSION_RUN_HEADER, &rid)
        .header(SESSION_NODE_HEADER, &nid)
        .json(&serde_json::json!({ "iter": iter, "auto": auto }))
        .send()
    {
        Ok(r) => r,
        Err(e) => return complete_breakdown(&format!("failed to reach daemon: {e}")),
    };

    let status = resp.status();
    let raw = resp.text().unwrap_or_default();
    // The success body of `POST …/done` is the bare text `ok`, so a parse failure
    // is expected there and must not be treated as a breakdown.
    let body: serde_json::Value = serde_json::from_str(&raw).unwrap_or(serde_json::Value::Null);

    if status.is_success() {
        let text = noop_text("complete", &nid, &body)
            .unwrap_or_else(|| format!("Node {nid} marked complete."));
        eprintln!("{text}");
        return std::process::ExitCode::SUCCESS;
    }

    // A 5xx is a breakdown, not a verdict: the daemon could not decide, so nothing
    // was ruled and `pdo fail` is the right escalation. One 5xx is a ruling all
    // the same: see [`ruled_despite_server_error`].
    if status.is_server_error() && !ruled_despite_server_error(&body) {
        return complete_breakdown(&format!("daemon returned {status}: {raw}"));
    }
    let Some(slug) = body.get("error").and_then(|v| v.as_str()) else {
        return complete_breakdown(&format!(
            "daemon returned {status} with an unreadable body: {raw}"
        ));
    };
    let recoverable = body.get("recoverable").and_then(|v| v.as_bool());

    eprintln!(
        "{}",
        complete_refusal_text(slug, recoverable, status, &body)
    );

    match recoverable {
        Some(true) => std::process::ExitCode::from(EXIT_REFUSED_RECOVERABLE),
        // Unknown recoverability is treated as terminal: the expensive mistake is
        // appending a second failure, not skipping a retry.
        Some(false) | None => std::process::ExitCode::from(EXIT_REFUSED_TERMINAL),
    }
}

/// A `5xx` whose body says the daemon has **already ruled** (CORE-405):
/// `delivery_failed` keeps its `500` (an infra give-up, ADR-0049), yet the
/// daemon recorded `NodeInterrupted` and parked the Run awaiting the user
/// before answering. Read as a breakdown, it made a script's tail run
/// `pdo fail`, which buried the « push of the Run's branch … failed » cause
/// under a « pdo complete refused » failure. Any other `5xx` decided nothing.
fn ruled_despite_server_error(body: &serde_json::Value) -> bool {
    body.get("error").and_then(|v| v.as_str()) == Some(DELIVERY_FAILED)
}

/// The `1` arm of `pdo complete`: transport, missing env, unreadable body, a `5xx` other than `delivery_failed`.
/// The **only** arm where `pdo fail` is the right advice.
pub fn complete_breakdown(detail: &str) -> std::process::ExitCode {
    eprintln!(
        "pdo complete FAILED to get a verdict — {detail}\n\
         Nothing was decided about this node. Retry, or signal the problem with \
         `pdo fail --reason \"…\"`."
    );
    std::process::ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A refused push answers `500 delivery_failed`, yet the daemon already
    /// interrupted the node: `pdo complete` reads it as a ruling (exit 4), so a
    /// script's tail does not bury the cause under `pdo fail` (CORE-405). Any
    /// other 5xx stays a breakdown.
    #[test]
    fn a_delivery_failure_is_a_ruling() {
        assert!(ruled_despite_server_error(
            &serde_json::json!({ "error": "delivery_failed", "recoverable": false })
        ));
        assert!(!ruled_despite_server_error(
            &serde_json::json!({ "error": "internal_error", "recoverable": false })
        ));
        assert!(!ruled_despite_server_error(&serde_json::Value::Null));
    }
}
