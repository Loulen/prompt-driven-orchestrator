//! The agent's input of a node (CORE-488), over a real daemon: `POST …/input`
//! empties it then types a text, no Enter; `POST …/input/take` reads it then
//! empties it — through the Profil de saisie of the node's harness (the
//! `claude` floor here: a `❯` line between two rules). The node's pane is a
//! `sleep` whose tty echoes what is typed, so the test draws an input box in
//! it by typing one.

use pdo_session::domain::names::node_session_name;
use serde_json::{json, Value};

use crate::common::TestDaemon;
use crate::node_import::{
    open_terminal, pane_with, running_import_run, seed, tmux, wait_role, NODE,
};

async fn post(daemon: &TestDaemon, path: &str, body: Value) -> (u16, Value) {
    let resp = reqwest::Client::new()
        .post(format!("{}{path}", daemon.url()))
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = resp.status().as_u16();
    (status, resp.json().await.unwrap_or(Value::Null))
}

/// Type an input box holding `text` into the pane (its tty echoes it).
pub(crate) async fn draw_box(daemon: &TestDaemon, session: &str, text: &str) {
    let rule = "─".repeat(30);
    for line in [rule.as_str(), &format!("❯ {text}"), rule.as_str()] {
        tmux(daemon, &["send-keys", "-t", session, "-l", line]);
        tmux(daemon, &["send-keys", "-t", session, "Enter"]);
    }
    pane_with(daemon, session, &[text]).await;
}

#[tokio::test]
async fn the_agent_s_input_is_taken_and_written_through_the_profile() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let run_id = running_import_run(&daemon).await;
    let session = node_session_name(&run_id, NODE, 1);
    let input = format!("/runs/{run_id}/nodes/{NODE}/input");
    let take = format!("{input}/take");

    // The pane shows no input box yet: nothing is typed.
    let (status, body) = post(&daemon, &input, json!({ "text": "draft" })).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (409, Some("input_unreadable")),
        "{body}"
    );

    draw_box(&daemon, &session, "what the pilot typed").await;
    let (status, body) = post(&daemon, &take, json!({})).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body,
        json!({ "ok": true, "iter": 1, "text": "what the pilot typed" })
    );

    draw_box(&daemon, &session, "left over").await;
    let (status, body) = post(&daemon, &input, json!({ "text": "my <draft>" })).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body, json!({ "ok": true, "iter": 1 }));
    pane_with(&daemon, &session, &["my <draft>"]).await;

    let (status, body) = post(
        &daemon,
        &format!("/runs/{run_id}/nodes/ghost/input/take"),
        json!({}),
    )
    .await;
    assert_eq!(
        (status, body["error"].as_str()),
        (404, Some("node_not_found"))
    );
}

#[tokio::test]
async fn a_terminal_another_poste_drives_is_left_alone() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let run_id = running_import_run(&daemon).await;
    let session = node_session_name(&run_id, NODE, 1);
    let mut a = open_terminal(&daemon, &session, "posteA").await;
    wait_role(&mut a, "solo").await;
    draw_box(&daemon, &session, "hers").await;

    let (status, body) = post(
        &daemon,
        &format!("/runs/{run_id}/nodes/{NODE}/input/take"),
        json!({ "poste": "posteB" }),
    )
    .await;
    assert_eq!(
        (status, body["error"].as_str()),
        (409, Some("not_pilot")),
        "{body}"
    );
    let (status, body) = post(
        &daemon,
        &format!("/runs/{run_id}/nodes/{NODE}/input"),
        json!({ "text": "mine", "poste": "posteB" }),
    )
    .await;
    assert_eq!(
        (status, body["error"].as_str()),
        (409, Some("not_pilot")),
        "{body}"
    );
}
