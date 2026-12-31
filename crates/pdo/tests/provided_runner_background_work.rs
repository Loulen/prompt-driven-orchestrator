//! CORE-532 (ADR-0113 §1, ADR-0133): the background work of an agent on a
//! Runner an extension provides, at the runner-contract seam, the test
//! extension as the provider. The daemon reads that work in its Miroir des
//! transcripts, which the Relais de transcript fills a beat late:
//!
//! - a turn end relayed by the Runner carries its transcript before it: with
//!   a Relais whose beat never comes during the test (the mirror lags), the
//!   turn end of an agent whose background command runs declares no wait;
//!   once the command's end is in the transcript, the next turn end does;
//! - a Run whose node waits for a person while its agent's background work is
//!   open is not set aside (the work would die with the session); once the
//!   work ended, it is. The launch counts wherever it is in the transcript
//!   (CORE-740).
//!
//! The session is a shell, not a real `claude`: its transcript is written
//! where `claude` writes it on the Runner, cut from real Claude Code
//! transcripts (`pdo-harness` fixtures).

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use crate::common::TestDaemon;
use crate::provided_runner::{
    agent_fixture_with, create_run, fixture_of, run_state, runner_worktree, wait_node, worktree,
    Fixture,
};
use crate::provided_runner_resume_point::{
    asks_with_its_resume_point, holds_a_conversation, on_two_runners, until,
};
use crate::test_extension::runners::RUNNER;
use crate::turn_end_background_work::long_reads;

/// A background command launched, then a turn that ended on a text.
const LAUNCHED: &str =
    include_str!("../../pdo-harness/tests/fixtures/background_work/bash_launched.jsonl");
/// The notification of that command's end.
const COMPLETED: &str =
    include_str!("../../pdo-harness/tests/fixtures/background_work/bash_completed.jsonl");
const TURN_ENDED: &str =
    include_str!("../../pdo-harness/tests/fixtures/turn_state/turn_ended.jsonl");

/// One interactive agent node `w`: its turn end declares the wait.
const INTERACTIVE_YAML: &str = r#"name: two-on-runner
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: w
    name: w
    type: agent
    interactive: true
    outputs:
      - name: out
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: w, port: in }
  - source: { node: w, port: out }
    target: { node: end, port: result }
"#;

/// The session on the Runner: at each `TURN` the test leaves, ends a turn
/// as `claude`'s `Stop` hook does (`pdo wait-user --turn-ended`, relayed by
/// the Runner), then says so (`turn.done`).
const ENDS_TURNS: &str = "while :; do \
     while [ ! -f TURN ]; do sleep 0.1; done; rm -f TURN; \
     pdo wait-user --turn-ended > turn.out 2>&1; mv turn.out turn.done; \
     done";

/// `claude`'s transcript of `w` on the Runner.
pub(crate) async fn runner_transcript(f: &Fixture, run_id: &str, clone: &Path) -> PathBuf {
    let sid = f.daemon.pinned_session_id(run_id, "w").await;
    let dir = f
        .daemon
        .repo_root()
        .join("runner-home/.claude/projects")
        .join(pdo_harness::claude_transcript::encode_working_dir(clone));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(format!("{sid}.jsonl"))
}

/// The same transcript in the daemon's mirror.
pub(crate) async fn mirrored(f: &Fixture, run_id: &str) -> PathBuf {
    let sid = f.daemon.pinned_session_id(run_id, "w").await;
    f.daemon
        .repo_root()
        .join(".pdo/runs")
        .join(run_id)
        .join("transcripts")
        .join(pdo_harness::claude_transcript::encode_working_dir(
            &worktree(&f.daemon, run_id),
        ))
        .join(format!("{sid}.jsonl"))
}

pub(crate) fn append(path: &Path, text: &str) {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    file.write_all(text.as_bytes()).unwrap();
}

pub(crate) fn open_in(path: &Path) -> bool {
    std::fs::read_to_string(path)
        .is_ok_and(|t| pdo_harness::probes::background_work_open("claude", &t))
}

/// The session ends a turn; until the Runner answered its hook.
async fn end_turn(clone: &Path) {
    let _ = std::fs::remove_file(clone.join("turn.done"));
    std::fs::write(clone.join("TURN"), "").unwrap();
    until("the turn end relayed", Duration::from_secs(30), || {
        clone.join("turn.done").exists()
    })
    .await;
}

async fn kinds(daemon: &TestDaemon, run_id: &str) -> Vec<String> {
    let events = daemon.get_json(&format!("/runs/{run_id}/events")).await;
    events
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["kind"].as_str().map(String::from))
        .collect()
}

#[tokio::test]
async fn a_turn_end_on_a_runner_reads_its_background_work_before_any_beat() {
    let f = fixture_of(
        INTERACTIVE_YAML,
        vec![("w", "do it".to_string())],
        |setup| {
            setup.tmux_cmd = Some(ENDS_TURNS.to_string());
            // No beat of the Relais during the test: only the turn end carries
            // the transcript.
            setup.transcript_ms = 600_000;
        },
    )
    .await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    let transcript = runner_transcript(&f, &run_id, &clone).await;

    // The agent launched a background command and ended its turn.
    append(&transcript, &format!("{LAUNCHED}{TURN_ENDED}"));
    let mirror = mirrored(&f, &run_id).await;
    assert!(!open_in(&mirror), "the mirror lags: no beat yet");
    end_turn(&clone).await;
    let out = std::fs::read_to_string(clone.join("turn.done")).unwrap_or_default();
    let run = run_state(&f.daemon, &run_id).await;
    assert_eq!(run["nodes"]["w"]["status"], "running", "{out}\n{run:#}");
    assert_eq!(run["status"], "running", "{run:#}");
    assert!(open_in(&mirror), "the turn end carried it: {out}");
    assert!(
        !kinds(&f.daemon, &run_id)
            .await
            .iter()
            .any(|k| k == "node_awaiting_user"),
        "{out}"
    );

    // Its end woke the agent, which handed back: now it waits.
    append(&transcript, &format!("{COMPLETED}{TURN_ENDED}"));
    end_turn(&clone).await;
    let run = wait_node(&f.daemon, &run_id, "w", "awaiting_user").await;
    assert_eq!(
        run["nodes"]["w"]["awaiting"]["cause"], "turn_ended",
        "{run:#}"
    );
}

/// `POST /runs/{run_id}/set-aside`: its status and its body.
async fn set_aside(daemon: &TestDaemon, run_id: &str, body: Value) -> (u16, Value) {
    let resp = reqwest::Client::new()
        .post(format!("{}/runs/{run_id}/set-aside", daemon.url()))
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = resp.status().as_u16();
    (status, resp.json().await.unwrap_or(Value::Null))
}

#[tokio::test]
async fn a_run_whose_waiting_node_has_background_work_open_is_not_set_aside() {
    let f = agent_fixture_with(on_two_runners).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    holds_a_conversation(&f, &run_id, &clone).await;
    asks_with_its_resume_point(&f, &run_id, &clone).await;

    // It waits for a person, its background command still running.
    let (transcript, mirror) = (
        runner_transcript(&f, &run_id, &clone).await,
        mirrored(&f, &run_id).await,
    );
    let after = format!("{}{TURN_ENDED}", long_reads());
    let window = pdo_run::application::stale::detector::TRANSCRIPT_TAIL_BYTES as usize;
    assert!(after.len() > window, "the launch is far from the end");
    append(&transcript, &format!("{LAUNCHED}{after}"));
    let written = std::fs::metadata(&transcript).unwrap().len();
    until(
        "the whole transcript in the mirror",
        Duration::from_secs(20),
        || std::fs::metadata(&mirror).is_ok_and(|m| m.len() == written),
    )
    .await;
    until(
        "the open work in the mirror",
        Duration::from_secs(20),
        || open_in(&mirror),
    )
    .await;

    let (status, body) = set_aside(&f.daemon, &run_id, json!({})).await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["error"], "node_working", "{body}");
    assert_eq!(body["node_id"], "w", "{body}");
    assert!(
        body["message"]
            .as_str()
            .is_some_and(|m| m.contains("background work")),
        "{body}"
    );
    // Past a delay too, through the extension's Host.
    let refusal = f
        .control
        .runners
        .set_aside(&run_id, Some(Duration::from_secs(1)))
        .await
        .unwrap_err();
    assert_eq!(refusal.code, "turn_not_ended", "{refusal}");
    // Its session left alone, on its Runner.
    let run = run_state(&f.daemon, &run_id).await;
    assert!(run["set_aside"].is_null(), "{run:#}");
    assert_eq!(run["runner"], RUNNER, "{run:#}");
    assert_eq!(run["nodes"]["w"]["status"], "awaiting_user", "{run:#}");
    assert!(f.control.runners.forgotten().is_empty());

    // The work ended: set aside.
    append(&transcript, &format!("{COMPLETED}{TURN_ENDED}"));
    until(
        "the ended work in the mirror",
        Duration::from_secs(20),
        || {
            std::fs::read_to_string(&mirror).is_ok_and(|t| t.contains("<task-notification>"))
                && !open_in(&mirror)
        },
    )
    .await;
    let (status, body) = set_aside(&f.daemon, &run_id, json!({})).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["nodes"], json!(["w"]), "{body}");
}
