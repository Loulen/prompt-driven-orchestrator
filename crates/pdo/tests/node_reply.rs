//! The **Réponse** from a node's panel (CORE-365), over a real daemon:
//!
//! - `POST …/reply` pastes the text into the node's session **and submits
//!   it**, during the agent's turn as well as during a wait;
//! - it lifts the declared wait (`NodeResumed`, source `reply`), with no
//!   take-over: a spectator poste replies and the pilot keeps the terminal;
//! - a `script` node and a node with no live session refuse it by name, and an
//!   extension refusing `Node × send_text` refuses it;
//! - a screen without the input box of the node's harness (the `claude`
//!   floor: a `❯` line between two rules), a dialog, refuses it by name
//!   (CORE-630). The node's pane is a `sleep` whose tty echoes what is typed:
//!   a test draws an input box in it by typing one.

use pdo::extension_api::{ResourceKind, Verb};
use pdo_session::domain::names::node_session_name;
use serde_json::{json, Value};

use crate::common::TestDaemon;
use crate::declared_wait::{create_run, get_json, wait_node_status, wait_user};
use crate::node_agent_input::draw_box;
use crate::node_import::{
    open_terminal, pane_with, running_import_run, seed, tmux, wait_role, NODE,
};
use crate::test_extension::{Refusal, TestExtension};

async fn reply(
    daemon: &TestDaemon,
    run_id: &str,
    node: &str,
    text: &str,
    poste: Option<&str>,
) -> (u16, Value) {
    let mut body = json!({ "text": text });
    if let Some(poste) = poste {
        body["poste"] = json!(poste);
    }
    let resp = reqwest::Client::new()
        .post(format!("{}/runs/{run_id}/nodes/{node}/reply", daemon.url()))
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = resp.status().as_u16();
    (status, resp.json().await.unwrap_or(Value::Null))
}

fn kinds(log: &Value, kind: &str) -> Vec<Value> {
    log.as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter(|e| e["kind"] == kind)
        .cloned()
        .collect()
}

#[tokio::test]
async fn a_reply_during_the_agent_s_turn_is_submitted() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let run_id = running_import_run(&daemon).await;
    let session = node_session_name(&run_id, NODE, 1);
    draw_box(&daemon, &session, "left over").await;

    let (status, body) = reply(&daemon, &run_id, NODE, "also check the logs", None).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body,
        json!({ "ok": true, "iter": 1, "resumed": false, "pilot_elsewhere": false })
    );
    // The pane (a `sleep`, whose tty echoes input) shows the text, and the
    // Enter moved the cursor to the start of the next line.
    pane_with(&daemon, &session, &["also check the logs"]).await;
    let cursor = tmux(&daemon, &["display", "-p", "-t", &session, "#{cursor_x}"]);
    assert_eq!(cursor.trim(), "0", "the reply was submitted");
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["nodes"][NODE]["status"], "running", "{run}");

    // Blank or too long: 400; unknown node: 404.
    let (status, body) = reply(&daemon, &run_id, NODE, "  ", None).await;
    assert_eq!((status, body["error"].as_str()), (400, Some("empty_text")));
    let long = "x".repeat(16 * 1024 + 1);
    let (status, body) = reply(&daemon, &run_id, NODE, &long, None).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (400, Some("text_too_long"))
    );
    let (status, body) = reply(&daemon, &run_id, "ghost", "hello", None).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (404, Some("node_not_found"))
    );
}

/// CORE-693: the pane was left scrolled up, where keys are tmux commands: the
/// agent still reads the whole reply, submitted.
#[tokio::test]
async fn a_reply_to_a_scrolled_up_terminal_is_submitted_whole() {
    let rule = "─".repeat(30);
    let agent = format!(
        "seq 1 220; printf '%s\\n' '{rule}' '❯ ' '{rule}'; \
         while IFS= read -r line; do printf '%s\\n' \"$line\" >> got; done"
    );
    let daemon = TestDaemon::spawn_with_override(seed, Some(agent))
        .await
        .unwrap();
    let run_id = running_import_run(&daemon).await;
    let session = node_session_name(&run_id, NODE, 1);
    pane_with(&daemon, &session, &["220", "❯"]).await;
    tmux(&daemon, &["copy-mode", "-e", "-t", &session]);
    tmux(
        &daemon,
        &["send-keys", "-t", &session, "-X", "-N", "10", "scroll-up"],
    );
    let mode = tmux(
        &daemon,
        &["display", "-p", "-t", &session, "#{pane_in_mode}"],
    );
    assert_eq!(mode.trim(), "1", "scrolled up");

    let (status, body) = reply(&daemon, &run_id, NODE, "also check the logs", None).await;
    assert_eq!(status, 200, "{body}");
    let got = daemon
        .repo_root()
        .join(".pdo/runs")
        .join(&run_id)
        .join("worktree/got");
    let read = || std::fs::read_to_string(&got).unwrap_or_default();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    while read().is_empty() && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(read(), "also check the logs\n");
}

#[tokio::test]
async fn a_spectator_s_reply_lifts_the_wait_and_the_pilot_keeps_the_terminal() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let run_id = running_import_run(&daemon).await;
    let session = node_session_name(&run_id, NODE, 1);
    let mut a = open_terminal(&daemon, &session, "posteA").await;
    wait_role(&mut a, "solo").await;
    let mut b = open_terminal(&daemon, &session, "posteB").await;
    wait_role(&mut b, "spectator").await;
    let (status, body) = wait_user(&daemon, &run_id, NODE, Some("Which retention?")).await;
    assert_eq!(status, 200, "{body}");
    wait_node_status(&daemon, &run_id, NODE, "awaiting_user").await;
    // Poste A's terminal took the hand once, before any reply.
    let before = get_json(&daemon, &format!("/runs/{run_id}/events")).await;
    let taken_over = kinds(&before, "node_taken_over").len();

    let (status, body) = reply(&daemon, &run_id, NODE, "30 days", Some("posteB")).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body,
        json!({ "ok": true, "iter": 1, "resumed": true, "pilot_elsewhere": true })
    );
    wait_node_status(&daemon, &run_id, NODE, "running").await;
    pane_with(&daemon, &session, &["30 days"]).await;

    let log = get_json(&daemon, &format!("/runs/{run_id}/events")).await;
    let resumed = kinds(&log, "node_resumed");
    assert_eq!(resumed.len(), 1, "{log:#}");
    assert_eq!(resumed[0]["payload"]["source"], "reply", "{log:#}");
    assert_eq!(
        kinds(&log, "node_taken_over").len(),
        taken_over,
        "the reply takes no control: {log:#}"
    );

    // The pilot's own reply is not elsewhere; B still watches.
    draw_box(&daemon, &session, "hers").await;
    let (status, body) = reply(&daemon, &run_id, NODE, "and log it", Some("posteA")).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["pilot_elsewhere"], false, "{body}");
}

#[tokio::test]
async fn a_script_node_and_an_ended_session_refuse_the_reply() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let run_id = create_run(&daemon, "import-script", None).await;
    wait_node_status(&daemon, &run_id, "scripter", "running").await;
    let (status, body) = reply(&daemon, &run_id, "scripter", "hello", None).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (409, Some("node_is_script")),
        "{body}"
    );

    let run_id = running_import_run(&daemon).await;
    let session = node_session_name(&run_id, NODE, 1);
    tmux(&daemon, &["kill-session", "-t", &session]);
    let (status, body) = reply(&daemon, &run_id, NODE, "hello", None).await;
    // The liveness sweep may already have ended the node (and the Run).
    assert_eq!(status, 409, "{body}");
    assert!(
        ["node_session_not_live", "run_not_live"].contains(&body["error"].as_str().unwrap()),
        "{body}"
    );
}

#[tokio::test]
async fn an_extension_refusing_send_text_refuses_the_reply() {
    let (ext, _control) = TestExtension::new(Refusal::Only(
        ResourceKind::Node,
        Verb::Action("send_text".into()),
    ));
    let daemon = TestDaemon::spawn_with_extensions(seed, ext.boxed())
        .await
        .unwrap();
    let run_id = running_import_run(&daemon).await;
    let (status, body) = reply(&daemon, &run_id, NODE, "hello", None).await;
    assert_eq!(status, 403, "{body}");
    assert_eq!(body["error"], "operation_refused");
}

/// CORE-367: the answers `pdo wait-user --option … [--multi]` proposes ride
/// with the wait, read in the node's state; the Réponse that picks one lifts
/// the wait, and they go with it. `--multi` with no option is refused by name.
#[tokio::test]
async fn proposed_answers_ride_with_the_wait_and_go_with_it() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let run_id = running_import_run(&daemon).await;
    let declare = |body: Value| {
        let url = format!("{}/runs/{run_id}/nodes/{NODE}/wait-user", daemon.url());
        async move {
            let resp = reqwest::Client::new()
                .post(url)
                .json(&body)
                .send()
                .await
                .unwrap();
            let status = resp.status().as_u16();
            (status, resp.json::<Value>().await.unwrap_or(Value::Null))
        }
    };

    let (status, body) = declare(json!({ "iter": 1, "multi": true, "options": ["  "] })).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (400, Some("multi_without_options")),
        "{body}"
    );
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["nodes"][NODE]["status"], "running", "nothing declared");

    let (status, body) = declare(json!({
        "iter": 1,
        "message": "Which tickets?",
        "options": ["CORE-363", " CORE-365 ", "CORE-363"],
        "multi": true,
    }))
    .await;
    assert_eq!(status, 200, "{body}");
    wait_node_status(&daemon, &run_id, NODE, "awaiting_user").await;
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    let awaiting = &run["nodes"][NODE]["awaiting"];
    assert_eq!(
        awaiting["options"],
        json!(["CORE-363", "CORE-365"]),
        "{run}"
    );
    assert_eq!(awaiting["multi"], true, "{run}");

    // The same wait again is a no-op; a single choice refreshes it.
    let (_, body) = declare(json!({
        "iter": 1,
        "message": "Which tickets?",
        "options": ["CORE-363", "CORE-365"],
        "multi": true,
    }))
    .await;
    assert_eq!(body["noop"], true, "{body}");
    let (_, body) = declare(json!({
        "iter": 1,
        "message": "Which tickets?",
        "options": ["CORE-363", "CORE-365"],
    }))
    .await;
    assert_eq!(body["refreshed"], true, "{body}");
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert!(
        run["nodes"][NODE]["awaiting"].get("multi").is_none(),
        "{run}"
    );

    draw_box(
        &daemon,
        &node_session_name(&run_id, NODE, 1),
        "nothing typed",
    )
    .await;
    let (status, body) = reply(&daemon, &run_id, NODE, "CORE-363", None).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["resumed"], true, "{body}");
    wait_node_status(&daemon, &run_id, NODE, "running").await;
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert!(run["nodes"][NODE]["awaiting"].is_null(), "{run}");
}

/// CORE-630: a dialog of the harness where its input box was (a permission
/// request): the Réponse is refused by name, recoverable, nothing reaches the
/// pane and the wait stays; once the input box is back, the same Réponse goes.
#[tokio::test]
async fn a_reply_over_a_harness_dialog_is_refused_and_goes_once_it_is_answered() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let run_id = running_import_run(&daemon).await;
    let session = node_session_name(&run_id, NODE, 1);
    let (status, body) = wait_user(&daemon, &run_id, NODE, Some("Which retention?")).await;
    assert_eq!(status, 200, "{body}");
    wait_node_status(&daemon, &run_id, NODE, "awaiting_user").await;
    for line in ["Do you want to proceed?", "❯ 1. Yes", "  2. No"] {
        tmux(&daemon, &["send-keys", "-t", &session, "-l", line]);
        tmux(&daemon, &["send-keys", "-t", &session, "Enter"]);
    }
    pane_with(&daemon, &session, &["2. No"]).await;

    let (status, body) = reply(&daemon, &run_id, NODE, "30 days", None).await;
    assert_eq!(
        (
            status,
            body["error"].as_str(),
            body["recoverable"].as_bool()
        ),
        (409, Some("harness_dialog_on_screen"), Some(true)),
        "{body}"
    );
    let pane = tmux(&daemon, &["capture-pane", "-p", "-J", "-t", &session]);
    assert!(!pane.contains("30 days"), "nothing typed: {pane}");
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["nodes"][NODE]["status"], "awaiting_user", "{run}");

    draw_box(&daemon, &session, "").await;
    let (status, body) = reply(&daemon, &run_id, NODE, "30 days", None).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["resumed"], true, "{body}");
    pane_with(&daemon, &session, &["30 days"]).await;
}
