//! `pdo wait-user` and `pdo run wait`: declaring a wait on the user (by the
//! agent, or by the harness's hooks around its native question tool), and
//! waiting on the node's child runs.

use pdo_kernel::actor::{SESSION_NODE_HEADER, SESSION_RUN_HEADER};

use super::*;
use crate::application::children_wait::CHILDREN_WAIT_SERVER_MAX_SECS;

/// Exit code of `pdo run wait` when `--timeout` elapsed with no child settled
/// (ADR-0069 §3). Not a failure: the agent loops and calls again.
pub const EXIT_WAIT_TIMEOUT: u8 = crate::domain::children_wait_retry::EXIT_TIMEOUT;

/// `pdo wait-user [--message] [--option]… [--multi]` — declare the wait (#588
/// / ADR-0069 §1), of the node, or of the Session hébergée the process runs in
/// (ADR-0092), with the answers it proposes (CORE-367, a node's only). Exit
/// `0` declared or legal no-op · `3` refused by name (script node, no live
/// session, `--multi` without `--option`: still your turn, nothing terminal
/// happened) · `1` daemon unreachable.
pub fn run_wait_user(
    message: Option<String>,
    options: Vec<String>,
    multi: bool,
) -> std::process::ExitCode {
    use pdo_session::domain::proposed_answers::{proposed_answers, MULTI_WITHOUT_OPTIONS_MESSAGE};
    let message = message
        .as_deref()
        .map(pdo_session::domain::declared_wait::truncate_message)
        .filter(|m| !m.is_empty());
    let Ok(proposed) = proposed_answers(&options, multi) else {
        eprintln!(
            "pdo wait-user REFUSED — multi_without_options: {MULTI_WITHOUT_OPTIONS_MESSAGE}.\n\
             Nothing changed; it is still your turn. Do NOT run `pdo fail`."
        );
        return std::process::ExitCode::from(EXIT_REFUSED_RECOVERABLE);
    };
    if let Some(id) = hosted_session_claim() {
        if !proposed.is_empty() {
            eprintln!(
                "pdo wait-user: a hosted session shows no proposed answers — the --option are \
                 not sent; write them in the conversation."
            );
        }
        let request = http_client()
            .post(format!("{}/sessions/{id}/wait-user", cli_daemon_url()))
            .json(&serde_json::json!({ "message": message }));
        return wait_user_verdict(
            request,
            &format!("Hosted session {id}"),
            "The wait lifts when the user answers in its terminal (Enter).",
            message.as_deref(),
        );
    }
    let (rid, nid) = match (cli_run_id(), cli_node_id()) {
        (Ok(r), Ok(n)) => (r, n),
        (Err(e), _) | (_, Err(e)) => {
            eprintln!("pdo wait-user FAILED — {e:#}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let url = cli_daemon_url();
    let iter = cli_node_iter();
    let request = http_client()
        .post(format!("{url}/runs/{rid}/nodes/{nid}/wait-user"))
        .header(SESSION_RUN_HEADER, &rid)
        .header(SESSION_NODE_HEADER, &nid)
        .json(&serde_json::json!({
            "iter": iter,
            "message": message,
            "options": proposed.options,
            "multi": proposed.multi,
        }));
    let lifts = if proposed.is_empty() {
        "The wait lifts when the user answers in the PDO terminal (Enter) or releases completion."
    } else {
        "The node's panel shows your options as buttons; the user's pick reaches you as their \
         message. The wait lifts when the user answers (a pick, a reply, Enter in the PDO \
         terminal) or releases completion."
    };
    wait_user_verdict(request, &format!("Node {nid}"), lifts, message.as_deref())
}

/// The banner of the wait the harness's hook declares before its native
/// question tool (CORE-349), read off the hook's JSON input on stdin. `None`
/// when stdin is a terminal or its input cannot be read: the wait is then
/// declared without a message, never refused.
pub fn hook_banner_from_stdin() -> Option<String> {
    use std::io::{IsTerminal, Read};
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        return None;
    }
    let mut input = String::new();
    stdin.lock().take(1 << 20).read_to_string(&mut input).ok()?;
    pdo_session::domain::declared_wait::banner_from_hook_input(&input)
}

/// `pdo wait-user --lift` — the harness's hook once the user answered its
/// native question tool (CORE-349): lifts the `declared` wait of the node, or
/// of the hosted session, and nothing else. Exit `0` whether it lifted or found
/// nothing to lift (a refused completion, a node that does not wait) · `1` daemon unreachable or
/// not in a node session. Out of the help: never an agent's command.
pub fn run_wait_user_lift() -> std::process::ExitCode {
    if let Some(id) = hosted_session_claim() {
        let url = format!("{}/sessions/{id}/wait-user/lift", cli_daemon_url());
        return hook_verdict(hook_client().post(url), "lift", "nothing lifted");
    }
    let (rid, nid) = match hook_node() {
        Ok(Some(node)) => node,
        Ok(None) => return std::process::ExitCode::SUCCESS,
        Err(code) => return code,
    };
    let request = hook_client()
        .post(format!(
            "{}/runs/{rid}/nodes/{nid}/wait-user/lift",
            cli_daemon_url()
        ))
        .header(SESSION_RUN_HEADER, &rid)
        .header(SESSION_NODE_HEADER, &nid);
    hook_verdict(request, "lift", "nothing lifted")
}

/// `pdo wait-user --turn-ended` — the harness's hook on a turn end (CORE-364,
/// the `Stop` hook under `claude`): declares the `turn_ended` wait of an
/// interactive node, never over a wait already declared. Exit `0` whether it
/// declared or found nothing to declare (a node that is not interactive, a wait
/// already shown, a hosted session, a session gone) · `1` daemon unreachable or
/// not in a node session. Out of the help: never an agent's command.
pub fn run_wait_user_turn_ended() -> std::process::ExitCode {
    let (rid, nid) = match hook_node() {
        Ok(Some(node)) => node,
        Ok(None) => return std::process::ExitCode::SUCCESS,
        Err(code) => return code,
    };
    let request = hook_client()
        .post(format!(
            "{}/runs/{rid}/nodes/{nid}/wait-user/turn-ended",
            cli_daemon_url()
        ))
        .header(SESSION_RUN_HEADER, &rid)
        .header(SESSION_NODE_HEADER, &nid);
    hook_verdict(request, "turn-ended", "nothing declared")
}

/// The node a harness hook runs for: `None` in a Session hébergée (nothing to
/// do there), `Err(1)` outside any PDO session.
fn hook_node() -> Result<Option<(String, String)>, std::process::ExitCode> {
    if hosted_session_claim().is_some() {
        return Ok(None);
    }
    match session_env_claim() {
        Some(node) => Ok(Some(node)),
        None => {
            eprintln!("pdo wait-user FAILED — not in a PDO node session");
            Err(std::process::ExitCode::FAILURE)
        }
    }
}

fn hook_client() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder()
        .default_headers(pdo_kernel::env::cli_headers())
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .unwrap_or_default()
}

/// Send a harness hook's `request`. A verdict of the
/// daemon, whatever it is, exits `0`: the hook must never fail the harness's
/// tool nor its turn.
fn hook_verdict(
    request: reqwest::blocking::RequestBuilder,
    flag: &str,
    nothing: &str,
) -> std::process::ExitCode {
    let resp = request
        .json(&serde_json::json!({ "iter": cli_node_iter() }))
        .send();
    match resp {
        Ok(r) if r.status().is_success() => std::process::ExitCode::SUCCESS,
        Ok(r) => {
            // A refusal by the extensions or a run that went away: nothing to
            // do from here.
            eprintln!(
                "pdo wait-user --{flag}: {nothing} — daemon returned {}",
                r.status()
            );
            std::process::ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("pdo wait-user --{flag} FAILED to reach the daemon — {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// Send the declaration `request` of `who`'s wait and say its verdict, with
/// `lifts`, how the wait lifts.
fn wait_user_verdict(
    request: reqwest::blocking::RequestBuilder,
    who: &str,
    lifts: &str,
    message: Option<&str>,
) -> std::process::ExitCode {
    let resp = match request.send() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("pdo wait-user FAILED to reach the daemon — {e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let status = resp.status();
    let raw = resp.text().unwrap_or_default();
    let body: serde_json::Value = serde_json::from_str(&raw).unwrap_or(serde_json::Value::Null);
    if status.is_success() {
        let noop = body.get("noop").and_then(|v| v.as_bool()) == Some(true);
        let refreshed = body.get("refreshed").and_then(|v| v.as_bool()) == Some(true);
        let what = if noop {
            "already awaiting the user — nothing to do (legal no-op)"
        } else if refreshed {
            "still awaiting the user — the banner now shows your new message"
        } else {
            "now awaiting the user"
        };
        eprintln!(
            "{who} is {what}.{}\n{lifts} Keep the conversation going; never block on it.",
            message
                .map(|m| format!(" Banner: “{m}”"))
                .unwrap_or_default()
        );
        return std::process::ExitCode::SUCCESS;
    }
    if status.is_server_error() {
        eprintln!("pdo wait-user FAILED to get a verdict — daemon returned {status}: {raw}");
        return std::process::ExitCode::FAILURE;
    }
    let slug = body
        .get("error")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown");
    let refused = pdo_kernel::authorization::Denied::from_body(&body).map(|d| d.for_an_agent());
    let detail = refused.as_deref().unwrap_or_else(|| {
        body.get("message")
            .and_then(|v| v.as_str())
            .unwrap_or(raw.as_str())
    });
    eprintln!(
        "pdo wait-user REFUSED — {slug}: {detail}.\nNothing changed; it is still your turn. \
         Do NOT run `pdo fail`."
    );
    std::process::ExitCode::from(EXIT_REFUSED_RECOVERABLE)
}

/// `pdo run wait [--all] [--timeout <s>]` — the blocking pull on the children
/// long-poll (#588 / ADR-0069 §3). Exit `0` with one JSON line per settled child
/// (or a `noop` line when no child was active) · `2` timeout, nothing on stdout ·
/// `1` the daemon never answered (its first request cannot connect, or
/// `--timeout` elapsed before any answer), refused, or not in a node session.
///
/// A daemon lost mid-wait (restart, slow period) does not end the call
/// (CORE-558): it retries with a growing delay and the same `since`, one stderr
/// line per attempt, until `--timeout` elapses (forever without it). The
/// decision is [`WaitLoop`]'s; this function only does the I/O.
pub fn run_run_wait(all: bool, timeout: Option<u64>) -> std::process::ExitCode {
    use crate::domain::children_wait_retry::{
        classify_status, Attempt, Next, StatusClass, WaitLoop,
    };
    use std::process::ExitCode;
    use std::time::{Duration, Instant};

    let Some((run_id, node_id)) = session_env_claim() else {
        eprintln!(
            "pdo run wait REFUSED — not_in_node_session: this command only makes sense from a \
             PDO node session (PDO_RUN_ID / PDO_NODE_ID are not both set)."
        );
        return ExitCode::FAILURE;
    };
    let url = cli_daemon_url();
    let client = reqwest::blocking::Client::builder()
        .default_headers(pdo_kernel::env::cli_headers())
        .timeout(Duration::from_secs(CHILDREN_WAIT_SERVER_MAX_SECS + 15))
        .build()
        .expect("reqwest client");
    let deadline = timeout.map(|t| Instant::now() + Duration::from_secs(t));
    // `since` comes from the daemon's clock (echoed back on every timeout), so a
    // child that settles between two polls, or during an outage, is still
    // caught; the client's clock stands in only until the daemon first answers.
    let mut wait = WaitLoop::new(pdo_kernel::clock::now_iso(), deadline);
    loop {
        let server_wait = match wait.before_poll(Instant::now(), CHILDREN_WAIT_SERVER_MAX_SECS) {
            Ok(secs) => secs,
            Err(code) => return run_wait_exit(code, "no answer before --timeout elapsed"),
        };
        let mut req = client
            .get(format!("{url}/runs/{run_id}/nodes/{node_id}/children/wait"))
            .query(&[
                ("all", all.to_string()),
                ("timeout_secs", server_wait.to_string()),
            ])
            .header(SESSION_RUN_HEADER, &run_id)
            .header(SESSION_NODE_HEADER, &node_id);
        if let Some(s) = wait.since() {
            req = req.query(&[("since", s)]);
        }
        let answer = req.send().and_then(|r| {
            let status = r.status();
            r.text().map(|raw| (status, raw))
        });
        // `cause` is the short reason of a retry line, `detail` the full one of
        // an exit.
        let (attempt, cause, detail) = match answer {
            Err(e) => {
                let (attempt, cause) = if e.is_connect() {
                    (Attempt::ConnectFailed, "cannot connect")
                } else if e.is_timeout() {
                    (Attempt::Transient, "timed out")
                } else {
                    (Attempt::Transient, "connection lost")
                };
                (attempt, cause.to_string(), e.to_string())
            }
            Ok((status, _)) if classify_status(status.as_u16()) == StatusClass::Transient => {
                let cause = format!("daemon returned {status}");
                (Attempt::Transient, cause.clone(), cause)
            }
            Ok((status, raw)) => {
                let body: serde_json::Value =
                    serde_json::from_str(&raw).unwrap_or(serde_json::Value::Null);
                if classify_status(status.as_u16()) == StatusClass::Verdict {
                    let slug = body
                        .get("error")
                        .and_then(|v| v.as_str())
                        .unwrap_or(raw.as_str());
                    eprintln!("pdo run wait REFUSED — daemon returned {status}: {slug}");
                    return ExitCode::FAILURE;
                }
                if wait.failures() > 0 {
                    eprintln!("pdo run wait: reconnected to the daemon");
                }
                if body.get("noop").and_then(|v| v.as_bool()) == Some(true) {
                    println!(
                        "{}",
                        serde_json::json!({
                            "noop": true,
                            "reason": body.get("reason").cloned().unwrap_or(serde_json::Value::Null),
                        })
                    );
                    return ExitCode::SUCCESS;
                }
                if let Some(children) = body.get("children").and_then(|v| v.as_array()) {
                    if !children.is_empty() {
                        for child in children {
                            println!("{child}");
                        }
                        return ExitCode::SUCCESS;
                    }
                }
                let since = body
                    .get("since")
                    .and_then(|v| v.as_str())
                    .map(str::to_string);
                (Attempt::TimedOut { since }, String::new(), String::new())
            }
        };
        match wait.step(attempt, Instant::now()) {
            Next::Poll => {}
            Next::Retry { after } => {
                eprintln!(
                    "pdo run wait: daemon unreachable ({cause}), retrying in {}s with the same since",
                    after.as_secs_f64().ceil() as u64
                );
                std::thread::sleep(after);
            }
            Next::Exit(code) => return run_wait_exit(code, &detail),
        }
    }
}

/// The exit [`WaitLoop`] decided: `2` (nothing on stdout) when `--timeout`
/// elapsed once the daemon answered, `1` when it never did (`detail` says why).
fn run_wait_exit(code: u8, detail: &str) -> std::process::ExitCode {
    if code != EXIT_WAIT_TIMEOUT {
        eprintln!("pdo run wait FAILED to reach the daemon — {detail}");
    }
    std::process::ExitCode::from(code)
}
