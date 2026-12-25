//! `pdo complete`: the completion of a node iteration, and how its refusal
//! reads in the agent's terminal.

use pdo_kernel::actor::{SESSION_NODE_HEADER, SESSION_RUN_HEADER};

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
    let client = reqwest::blocking::Client::builder()
        .default_headers(pdo_kernel::env::cli_headers())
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

/// What `pdo <command>` (`complete`, `skip` or `fail`) prints on a success that
/// changed nothing (`noop: true`). `None` for any other success body.
///
/// Only a settled completion makes `complete` and `skip` a no-op, so they say
/// that `node` was already complete. `fail` is one on any iteration that is
/// over (failed or stopped too) or never started: the reason says which.
pub(super) fn noop_text(command: &str, node: &str, body: &serde_json::Value) -> Option<String> {
    if body.get("noop").and_then(|v| v.as_bool()) != Some(true) {
        return None;
    }
    let reason = body
        .get("reason")
        .and_then(|v| v.as_str())
        .unwrap_or("the node iteration was already terminal");
    if command == "fail" {
        return Some(format!(
            "Nothing recorded for node {node} ({reason}).\n\
             `pdo fail` changed neither the node nor its run. Stop here."
        ));
    }
    Some(format!(
        "Node {node} was already complete — nothing to do ({reason}).\n\
         This is a legal duplicate, not a failure. Do NOT run `pdo fail`."
    ))
}

/// The slug of a delivery the daemon gave up on, after recording it.
const DELIVERY_FAILED: &str = "delivery_failed";

/// The slug of a completion the transition guard refuses: the Run is not live,
/// or the iteration cannot be completed. The refusal itself records nothing.
const COMPLETION_REJECTED: &str = "completion_rejected";

/// The slug of a completion asked for a node `waiting` for a session slot
/// (CORE-527): nothing recorded, and the calling session is not the node's.
const NODE_WAITING: &str = "node_waiting";

/// A `5xx` whose body says the daemon has **already ruled** (CORE-405):
/// `delivery_failed` keeps its `500` (an infra give-up, ADR-0049), yet the
/// daemon recorded `NodeInterrupted` and parked the Run awaiting the user
/// before answering. Read as a breakdown, it made a script's tail run
/// `pdo fail`, which buried the « push of the Run's branch … failed » cause
/// under a « pdo complete refused » failure. Any other `5xx` decided nothing.
fn ruled_despite_server_error(body: &serde_json::Value) -> bool {
    body.get("error").and_then(|v| v.as_str()) == Some(DELIVERY_FAILED)
}

/// What `pdo complete` prints on a refusal (#490, ADR-0035 §4): the headline
/// says whose turn it is, the middle what is wrong, the tail what to do. Pure,
/// so the wording an agent acts on is pinned by unit tests.
///
/// `children_pending` (ADR-0064) gets its own wording: the node is held by its
/// child runs, never FAILED (with a failed child it is parked awaiting the
/// user), and the agent of ANY parent node, which may not have the
/// `pdo-orchestrate` skill, is told to wait with `pdo run wait --all`.
fn complete_refusal_text(
    slug: &str,
    recoverable: Option<bool>,
    status: reqwest::StatusCode,
    body: &serde_json::Value,
) -> String {
    if slug == "children_pending" && recoverable.is_some() {
        return children_pending_refusal_text(recoverable == Some(true), body);
    }
    if slug == DELIVERY_FAILED {
        return delivery_failed_refusal_text(body);
    }
    if slug == NODE_WAITING {
        return node_waiting_refusal_text(body);
    }
    if slug == COMPLETION_REJECTED && recoverable == Some(false) {
        return completion_rejected_refusal_text(body);
    }
    let mut out = String::new();
    match recoverable {
        Some(true) => out.push_str(&format!(
            "pdo complete REFUSED — {}. The node is still running; it is still your turn.\n",
            refusal_headline(slug, body)
        )),
        Some(false) => out.push_str(&format!(
            "pdo complete REFUSED and the node is now FAILED — {}.\n\
             The daemon has already recorded the terminal event. `resume_run` is the only lever.\n",
            refusal_headline(slug, body)
        )),
        // No `recoverable` key: an older daemon. Say so instead of guessing which
        // side of the fence we are on.
        None => out.push_str(&format!(
            "pdo complete REFUSED — {} (daemon returned {status} without a `recoverable` \
             flag, so whether the node is still yours is unknown).\n",
            refusal_headline(slug, body)
        )),
    }
    out.push_str(&refusal_detail_lines(slug, body));
    out.push_str(match (slug, recoverable) {
        ("completion_not_released", Some(true)) => {
            "The node and its run are now awaiting the user (the daemon declared the \
             wait for you). Ask the user to choose **Auto-approve when ready** in the \
             **Approve** menu (or to click **Approve** to take the artifacts as they are). \
             When the user releases the node, PDO types a `[pdo-runtime]` line in this \
             terminal: then run `pdo complete` again. For any later question, declare it with \
             `pdo wait-user --message \"<question>\"`, unless a native question dialog PDO \
             frames declares it for you (your preamble says which).\n\
             Do NOT run `pdo fail`."
        }
        ("background_work_open", Some(true)) => {
            "Nothing to fix: wait for that work to end. Do NOT force the completion with a plain \
             `pdo complete`: it would kill the work. Do NOT run `pdo fail`."
        }
        (_, Some(true)) => {
            "Fix what is listed above, then run `pdo complete` again.\nDo NOT run `pdo fail`."
        }
        (_, Some(false)) => {
            "Do NOT run `pdo fail` — the failure is already recorded. Stop here and report it."
        }
        (_, None) => "Re-read the run state before acting. Do NOT run `pdo fail` blindly.",
    });
    out
}

/// The `delivery_failed` arm of [`complete_refusal_text`]: the node is
/// INTERRUPTED (never FAILED) and the Run awaits the user; the cause (the git
/// message of a refused push, say) is printed whole.
fn delivery_failed_refusal_text(body: &serde_json::Value) -> String {
    format!(
        "pdo complete REFUSED and the node is now INTERRUPTED — {}.\n\
         {}\
         The run is awaiting the user, who decides what happens to this work.\n\
         Do NOT run `pdo fail` — the interruption is already recorded. Stop here and report it.",
        refusal_headline(DELIVERY_FAILED, body),
        refusal_detail_lines(DELIVERY_FAILED, body),
    )
}

/// The `completion_rejected` arm of [`complete_refusal_text`]: the guard refused
/// the completion and wrote nothing, so the text claims no new status. The node
/// may be stopped, failed, or left unfinished by a Run that ended without it.
fn completion_rejected_refusal_text(body: &serde_json::Value) -> String {
    format!(
        "pdo complete REFUSED ({COMPLETION_REJECTED}) — {}.\n\
         This call changed nothing: the node keeps the status it had.\n\
         Do NOT run `pdo fail` — whatever ended the node or its run is already recorded. \
         Stop here and report it.",
        refusal_headline(COMPLETION_REJECTED, body),
    )
}

/// The `node_waiting` arm of [`complete_refusal_text`] (CORE-527): the node
/// waits for a session slot, so this session no longer holds it; nothing was
/// recorded, and its next session or a person completes it.
fn node_waiting_refusal_text(body: &serde_json::Value) -> String {
    node_waiting_text("complete", body)
}

/// The refusal `pdo fail` or `pdo skip` (`command`) prints when the daemon's
/// verdict leaves nothing for this session to do — today only `node_waiting`
/// (CORE-527) — so the CLI exits `4` instead of the `1` that reads « daemon
/// unreachable, signal the failure yourself ». `None` for any other body.
pub(super) fn agent_verdict_refusal_text(
    command: &str,
    body: &serde_json::Value,
) -> Option<String> {
    (body.get("error").and_then(|v| v.as_str()) == Some(NODE_WAITING))
        .then(|| node_waiting_text(command, body))
}

/// `pdo <command>` refused because the node is `waiting`: never says FAILED,
/// and tells the session to stop without `pdo fail`.
fn node_waiting_text(command: &str, body: &serde_json::Value) -> String {
    format!(
        "pdo {command} REFUSED (node_waiting) — {}.\n\
         Nothing was recorded: the node is NOT failed. It waits for a free session slot and \
         starts again in a new session, or a person marks it done.\n\
         This session no longer holds the node. Do NOT run `pdo fail`. Stop here.",
        refusal_headline(NODE_WAITING, body),
    )
}

/// The `children_pending` arm of [`complete_refusal_text`].
fn children_pending_refusal_text(still_your_turn: bool, body: &serde_json::Value) -> String {
    let message = body
        .get("message")
        .and_then(|v| v.as_str())
        .unwrap_or("this node is held by its child runs");
    if still_your_turn {
        format!(
            "pdo complete REFUSED (children_pending) — {message}.\n\
             The node is NOT failed: it is held until every child run it created is \
             terminal.\n\
             Run `pdo run wait --all` (it returns when your child runs have settled), then run \
             `pdo complete` again — once they are all terminal without failure, PDO also \
             completes the node by itself.\n\
             Do NOT run `pdo fail`."
        )
    } else {
        format!(
            "pdo complete REFUSED (children_pending) — {message}.\n\
             The node is NOT failed: it is now awaiting the user, who decides — retry the \
             failed child run, or force-complete the node.\n\
             Say which child failed and stop here. Do NOT run `pdo fail`."
        )
    }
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

/// One human sentence per refusal slug. An unknown slug is rendered **verbatim**
/// (ADR-0001): a client that does not recognise a cause must not hide it.
pub fn refusal_headline(slug: &str, body: &serde_json::Value) -> String {
    match slug {
        "missing_outputs" => "your declared outputs are incomplete".into(),
        "frontmatter_retry_pending" => {
            "your output frontmatter does not match the declared schema (you have one retry \
             left: fix it, then run `pdo complete` again)"
                .into()
        }
        "frontmatter_retry_exhausted" => {
            "your output frontmatter still did not match after the retry".into()
        }
        "script_validation_failed" => "this script node's declared outputs did not validate".into(),
        DELIVERY_FAILED => {
            "PDO could not deliver your work onto the run's branch — it is still on disk, \
             untouched"
                .into()
        }
        "merge_conflict" => "merging your sub-worktree into the pipeline branch conflicted".into(),
        COMPLETION_REJECTED => body
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("the run does not accept this completion")
            .to_string(),
        "completion_not_released" => {
            "the user has not released this interactive node for completion".into()
        }
        NODE_WAITING => "this node waits for a session slot and holds no session".into(),
        "background_work_open" => {
            "background work you launched is still running, so the turn-end completion waits \
             for it to end"
                .into()
        }
        "run_forgotten" => "this run has been forgotten (archived); it accepts nothing".into(),
        // A refused Operation: the sentence a person reads, then the cause.
        pdo_kernel::authorization::OPERATION_REFUSED => {
            pdo_kernel::authorization::Denied::from_body(body)
                .map(|denied| denied.for_an_agent())
                .unwrap_or_else(|| "operation refused".into())
        }
        // Unknown slug: hand it over as-is, plus whatever prose came with it.
        other => match body.get("message").and_then(|v| v.as_str()) {
            Some(m) => format!("{other}: {m}"),
            None => other.to_string(),
        },
    }
}

/// The actionable middle of the message: what exactly is wrong, one item per line.
/// Reads both shapes of the validation detail — flat (`violations`/`missing`) and
/// the `script` fail-fast's nested `detail` (ADR-0035 §5) — so the agent gets the
/// list either way.
pub fn refusal_detail_lines(slug: &str, body: &serde_json::Value) -> String {
    let mut out = String::new();

    let nested = body.get("detail");
    let missing = body
        .get("missing")
        .or_else(|| nested.and_then(|d| d.get("missing")))
        .and_then(|v| v.as_array());
    if let Some(missing) = missing {
        if !missing.is_empty() {
            out.push_str("Missing declared outputs:\n");
            for m in missing {
                if let Some(m) = m.as_str() {
                    out.push_str(&format!("  - {m}\n"));
                }
            }
            out.push_str(
                "Write each missing artefact to the path listed in your prompt preamble.\n",
            );
        }
    }

    let violations = body
        .get("violations")
        .or_else(|| nested.and_then(|d| d.get("violations")))
        .and_then(|v| v.as_array());
    if let Some(violations) = violations {
        if !violations.is_empty() {
            out.push_str("Frontmatter violations:\n");
            for v in violations {
                let port = v.get("port").and_then(|x| x.as_str()).unwrap_or("?");
                let field = v.get("field").and_then(|x| x.as_str()).unwrap_or("?");
                let reason = v.get("reason").and_then(|x| x.as_str()).unwrap_or("?");
                out.push_str(&format!("  - {port}.{field}: {reason}\n"));
            }
        }
    }

    if let Some(reason) = body.get("reason").and_then(|v| v.as_str()) {
        out.push_str(&format!("Reason: {reason}\n"));
    }
    // The guard's prose is already the headline; anything else's `message` is extra
    // context worth printing once.
    if slug != COMPLETION_REJECTED {
        if let Some(msg) = body.get("message").and_then(|v| v.as_str()) {
            if !msg.is_empty() && !slug.starts_with("run_") {
                out.push_str(&format!("Detail: {msg}\n"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CORE-666: a success that changed nothing says so, and claims neither a
    /// fresh skip nor a failure.
    #[test]
    fn a_noop_success_says_the_node_was_already_complete() {
        let body = serde_json::json!({
            "ok": true,
            "noop": true,
            "reason": "node a iter 1 is already completed: duplicate completion ignored",
        });
        for command in ["complete", "skip"] {
            let text = noop_text(command, "a", &body).expect("a no-op is read");
            assert!(text.contains("Node a was already complete"), "{text}");
            assert!(text.contains("nothing to do"), "{text}");
            assert!(text.contains("duplicate completion ignored"), "{text}");
            assert!(!text.contains("marked skipped"), "{text}");
            assert!(!text.contains("FAILED"), "{text}");
        }
    }

    /// CORE-666: a `pdo fail` on an iteration that is over (completed, but also
    /// failed or stopped) says that it recorded nothing, and claims neither a
    /// failure nor a completion.
    #[test]
    fn a_noop_failure_says_that_nothing_was_recorded() {
        let body = serde_json::json!({
            "ok": true,
            "noop": true,
            "reason": "node a iter 1 is already terminal: failure ignored",
        });
        let text = noop_text("fail", "a", &body).expect("a no-op is read");
        assert!(text.contains("Nothing recorded for node a"), "{text}");
        assert!(text.contains("failure ignored"), "{text}");
        assert!(!text.contains("marked failed"), "{text}");
        assert!(!text.contains("already complete"), "{text}");
    }

    /// CORE-666: the guard's refusal writes nothing, so the text never says
    /// that the node is now FAILED: here it is stopped.
    #[test]
    fn a_rejected_completion_claims_no_new_status() {
        let body = serde_json::json!({
            "error": "completion_rejected",
            "recoverable": false,
            "message": "run r is Halted: cannot complete node b iter 1 — resume the run first",
        });
        let text = complete_refusal_text(
            "completion_rejected",
            Some(false),
            reqwest::StatusCode::CONFLICT,
            &body,
        );
        assert!(text.contains("REFUSED"), "{text}");
        assert!(text.contains("run r is Halted"), "{text}");
        assert!(text.contains("changed nothing"), "{text}");
        assert!(text.contains("Do NOT run `pdo fail`"), "{text}");
        assert!(!text.contains("FAILED"), "{text}");
        assert!(!text.contains("failure is already recorded"), "{text}");
    }

    /// A success that did something keeps the command's own sentence.
    #[test]
    fn a_granted_success_is_not_read_as_a_noop() {
        for body in [
            serde_json::json!({ "ok": true, "skipped": true, "reason": "empty pool" }),
            serde_json::Value::Null,
        ] {
            for command in ["complete", "skip", "fail"] {
                assert_eq!(noop_text(command, "a", &body), None);
            }
        }
    }

    /// The first frontmatter refusal leaves the agent its one retry: the
    /// headline says so, instead of claiming the retry was already spent
    /// (CORE-231).
    #[test]
    fn the_first_frontmatter_refusal_announces_the_retry_left() {
        let pending = refusal_headline("frontmatter_retry_pending", &serde_json::json!({}));
        assert!(pending.contains("one retry left"), "{pending}");
        assert!(!pending.contains("was the ONE retry"), "{pending}");
        let exhausted = refusal_headline("frontmatter_retry_exhausted", &serde_json::json!({}));
        assert!(exhausted.contains("after the retry"), "{exhausted}");
    }

    /// CORE-496: nothing to fix on open background work, and never a forced
    /// completion that would kill it.
    #[test]
    fn the_background_work_text_says_wait_and_never_force() {
        let body = serde_json::json!({ "error": "background_work_open", "recoverable": true });
        let text = complete_refusal_text(
            "background_work_open",
            Some(true),
            reqwest::StatusCode::CONFLICT,
            &body,
        );
        assert!(text.contains("still running"), "{text}");
        assert!(text.contains("wait for that work to end"), "{text}");
        assert!(text.contains("Do NOT force"), "{text}");
        assert!(!text.contains("Fix what is listed above"), "{text}");
    }

    /// What `pdo complete` prints on a `children_pending` refusal is enough for
    /// an agent WITHOUT the `pdo-orchestrate` skill: it names
    /// `pdo run wait --all`, never says « orchestrator », and never claims the
    /// node FAILED — it is held, or (failed child) awaiting the user.
    #[test]
    fn the_children_pending_text_points_to_pdo_run_wait_and_never_says_failed() {
        let active = serde_json::json!({
            "error": "children_pending",
            "recoverable": true,
            "message": "node `worker` is held by its child runs: 1 active — wait for them \
                        with `pdo run wait --all`, then complete again",
        });
        let text = complete_refusal_text(
            "children_pending",
            Some(true),
            reqwest::StatusCode::CONFLICT,
            &active,
        );
        assert!(text.contains("Run `pdo run wait --all`"), "{text}");
        assert!(text.contains("`pdo complete` again"), "{text}");
        assert!(text.contains("Do NOT run `pdo fail`"), "{text}");
        assert!(
            text.contains("children_pending"),
            "the slug is visible: {text}"
        );
        assert!(!text.contains("orchestrator"), "{text}");
        assert!(!text.contains("now FAILED"), "{text}");

        let failed = serde_json::json!({
            "error": "children_pending",
            "recoverable": false,
            "message": "node `worker` is held by its child runs: 0 active, 1 failed — the node \
                        is awaiting the user: retry the failed child run or force-complete the node",
        });
        let text = complete_refusal_text(
            "children_pending",
            Some(false),
            reqwest::StatusCode::CONFLICT,
            &failed,
        );
        assert!(
            !text.contains("now FAILED"),
            "the node is NOT failed: {text}"
        );
        assert!(text.contains("awaiting the user"), "{text}");
        assert!(text.contains("Do NOT run `pdo fail`"), "{text}");
        assert!(!text.contains("orchestrator"), "{text}");
    }

    /// A refused push answers `500 delivery_failed`, yet the daemon already
    /// interrupted the node: `pdo complete` reads it as a ruling (exit 4), so a
    /// script's tail does not bury the cause under `pdo fail` (CORE-405). Any
    /// other 5xx stays a breakdown.
    #[test]
    fn a_delivery_failure_is_a_ruling_that_keeps_its_cause() {
        let body = serde_json::json!({
            "error": "delivery_failed",
            "recoverable": false,
            "message": "failed to deliver a's work: push of the Run's branch to its remote \
                        failed: remote: updates refused",
        });
        assert!(ruled_despite_server_error(&body));
        assert!(!ruled_despite_server_error(
            &serde_json::json!({ "error": "internal_error", "recoverable": false })
        ));
        assert!(!ruled_despite_server_error(&serde_json::Value::Null));

        let text = complete_refusal_text(
            "delivery_failed",
            Some(false),
            reqwest::StatusCode::INTERNAL_SERVER_ERROR,
            &body,
        );
        assert!(text.contains("now INTERRUPTED"), "{text}");
        assert!(!text.contains("FAILED"), "{text}");
        assert!(text.contains("remote: updates refused"), "{text}");
        assert!(text.contains("Do NOT run `pdo fail`"), "{text}");
    }

    /// CORE-527: a `waiting` node is never said FAILED, and the session is
    /// told to stop without `pdo fail`.
    #[test]
    fn the_node_waiting_text_never_says_failed() {
        let body = serde_json::json!({ "error": "node_waiting", "recoverable": false });
        let text = complete_refusal_text(
            "node_waiting",
            Some(false),
            reqwest::StatusCode::CONFLICT,
            &body,
        );
        assert!(text.contains("node_waiting"), "{text}");
        assert!(text.contains("waits for a session slot"), "{text}");
        assert!(!text.contains("now FAILED"), "{text}");
        assert!(text.contains("Do NOT run `pdo fail`"), "{text}");
    }

    /// CORE-527: `pdo fail` and `pdo skip` refused on a `waiting` node get
    /// the same guided text, under their own name.
    #[test]
    fn fail_and_skip_read_the_node_waiting_refusal() {
        let body = serde_json::json!({ "error": "node_waiting", "recoverable": false });
        for command in ["fail", "skip"] {
            let text = agent_verdict_refusal_text(command, &body).expect("node_waiting is read");
            assert!(
                text.starts_with(&format!("pdo {command} REFUSED (node_waiting)")),
                "{text}"
            );
            assert!(!text.contains("now FAILED"), "{text}");
            assert!(text.contains("Do NOT run `pdo fail`"), "{text}");
        }
    }

    /// Any other refusal of `pdo fail` / `pdo skip` keeps its raw breakdown.
    #[test]
    fn fail_and_skip_leave_other_refusals_raw() {
        for body in [
            serde_json::json!({ "error": "operation_refused" }),
            serde_json::Value::Null,
        ] {
            assert_eq!(agent_verdict_refusal_text("fail", &body), None);
        }
    }

    /// The other slugs keep their text.
    #[test]
    fn other_refusals_keep_their_text() {
        let body = serde_json::json!({ "error": "missing_outputs", "missing": ["out"] });
        let text = complete_refusal_text(
            "missing_outputs",
            Some(true),
            reqwest::StatusCode::CONFLICT,
            &body,
        );
        assert!(text.contains("it is still your turn"), "{text}");
        assert!(text.contains("  - out"), "{text}");
        let body = serde_json::json!({ "error": "frontmatter_retry_exhausted" });
        let text = complete_refusal_text(
            "frontmatter_retry_exhausted",
            Some(false),
            reqwest::StatusCode::CONFLICT,
            &body,
        );
        assert!(text.contains("the node is now FAILED"), "{text}");
    }
}
