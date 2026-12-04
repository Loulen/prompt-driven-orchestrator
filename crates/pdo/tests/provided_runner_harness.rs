//! The Affectation is asked with the harness the Run runs on (CORE-432), the
//! test extension as the provider, its Runners full (nothing starts: no
//! harness needs to be installed):
//!
//! - a Run that names none: the instance's default (`claude` out of the box,
//!   the instance's default harness once one is set);
//! - a Run that names one, over HTTP (`harness`, `agent_choice`) and the CLI
//!   (`--harness`);
//! - a fired Trigger: the harness it stores;
//! - a waiting Run asked again: the same harness;
//! - every harness the Run can launch (CORE-444): its own, then those its
//!   agent nodes pin or name, once each.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use serde_json::{json, Value};

use crate::common::{ensure_pdo_on_path, TestDaemon};
use crate::provided_runner::{script, seed, Fixture, PIPELINE, YAML};
use crate::test_extension::runners::Answer;
use crate::test_extension::{Refusal, TestExtension};

/// `start → free → pinned → custom → end`: three agents, the second pinned
/// to `opencode`, the third naming `pi` as its own Agent.
const PINNED_YAML: &str = r#"name: two-on-runner
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: free
    name: free
    type: agent
    outputs:
      - name: out
  - id: pinned
    name: pinned
    type: agent
    pin_harness: opencode
    outputs:
      - name: out
  - id: custom
    name: custom
    type: agent
    agent_choice: { mode: custom, harness: pi }
    outputs:
      - name: out
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: free, port: in }
  - source: { node: free, port: out }
    target: { node: pinned, port: in }
  - source: { node: pinned, port: out }
    target: { node: custom, port: in }
  - source: { node: custom, port: out }
    target: { node: end, port: result }
"#;

async fn full_runners(root: &Path) -> Fixture {
    ensure_pdo_on_path();
    let (extension, control) = TestExtension::new(Refusal::Nothing);
    control.runners.answer(Answer::Wait);
    let daemon = TestDaemon::spawn_at_with_extensions(root, extension.boxed())
        .await
        .unwrap();
    Fixture { daemon, control }
}

fn seeded() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    seed(YAML, vec![("a", script("a")), ("b", script("b"))])(root.path()).unwrap();
    root
}

/// `POST /runs` with `extra` over the minimal body: the id of the Run.
async fn post_run(f: &Fixture, root: &Path, extra: Value) -> String {
    let mut body = json!({ "pipeline": PIPELINE, "input": "hello", "target_repo": root });
    body.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    let resp = reqwest::Client::new()
        .post(format!("{}/runs", f.daemon.url()))
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = resp.status().as_u16();
    let created: Value = resp.json().await.unwrap();
    assert_eq!(status, 201, "{created}");
    created["run_id"].as_str().unwrap().to_string()
}

/// Every harness of the last Affectation asked for `run_id`.
fn asked_harnesses(f: &Fixture, run_id: &str) -> Vec<String> {
    f.control
        .runners
        .requests()
        .into_iter()
        .rev()
        .find(|r| r.run_id == run_id)
        .map(|r| r.harnesses)
        .unwrap_or_default()
}

/// The harness of the last Affectation asked for `run_id`.
fn asked_harness(f: &Fixture, run_id: &str) -> Option<String> {
    f.control
        .runners
        .requests()
        .into_iter()
        .rev()
        .find(|r| r.run_id == run_id)
        .and_then(|r| r.harness)
}

#[tokio::test]
async fn the_affectation_carries_the_harness_the_run_runs_on() {
    let root = seeded();
    let f = full_runners(root.path()).await;

    let inherited = post_run(&f, root.path(), json!({})).await;
    assert_eq!(asked_harness(&f, &inherited).as_deref(), Some("claude"));

    let named = post_run(&f, root.path(), json!({ "harness": "opencode" })).await;
    assert_eq!(asked_harness(&f, &named).as_deref(), Some("opencode"));

    let custom = post_run(
        &f,
        root.path(),
        json!({ "agent_choice": { "mode": "custom", "harness": "pi" } }),
    )
    .await;
    assert_eq!(asked_harness(&f, &custom).as_deref(), Some("pi"));

    // Asked again once a place may have freed (the oldest first, up to the
    // first that still waits): the same harness.
    f.control.runners.place_freed();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !f
        .control
        .runners
        .requests()
        .iter()
        .any(|r| r.waiting && r.run_id == inherited)
    {
        assert!(std::time::Instant::now() < deadline, "never asked again");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    for request in f.control.runners.requests() {
        let first = f
            .control
            .runners
            .requests()
            .into_iter()
            .find(|r| r.run_id == request.run_id)
            .unwrap();
        assert_eq!(request.harness, first.harness, "{request:?}");
    }

    // The instance's default harness, for a Run that inherits.
    let resp = reqwest::Client::new()
        .put(format!("{}/settings", f.daemon.url()))
        .json(&json!({ "default_harness": "copilot" }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let defaulted = post_run(&f, root.path(), json!({})).await;
    assert_eq!(asked_harness(&f, &defaulted).as_deref(), Some("copilot"));

    // The journal a person reads while the daemon runs.
    let journal = f.daemon.get_json("/ext/test/runners/requests").await;
    // Its two script nodes launch no harness: the Run's own alone.
    assert_eq!(asked_harnesses(&f, &custom), ["pi"]);
    let of = |run: &str| {
        journal
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["run_id"] == run)
            .map(|r| r["harness"].clone())
    };
    assert_eq!(of(&custom), Some(json!("pi")), "{journal:#}");
}

#[tokio::test]
async fn the_cli_and_a_trigger_hand_their_harness_to_the_affectation() {
    let root = seeded();
    let f = full_runners(root.path()).await;

    let url = f.daemon.url();
    let target = root.path().to_path_buf();
    let output = tokio::task::spawn_blocking(move || {
        Command::new(env!("CARGO_BIN_EXE_pdo"))
            .args([
                "run",
                "create",
                PIPELINE,
                "--input",
                "hello",
                "--harness",
                "opencode",
            ])
            .arg("--target-repo")
            .arg(target)
            .env("PDO_DAEMON_URL", url)
            .env_remove("PDO_RUN_ID")
            .env_remove("PDO_NODE_ID")
            .output()
            .unwrap()
    })
    .await
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let asked = f.control.runners.requests();
    assert!(!asked.is_empty(), "{asked:?}");
    assert!(
        asked
            .iter()
            .all(|r| r.harness.as_deref() == Some("opencode")),
        "{asked:?}"
    );

    let client = reqwest::Client::new();
    let trigger: Value = client
        .post(format!("{}/triggers", f.daemon.url()))
        .json(&json!({
            "name": "nightly",
            "pipeline_id": PIPELINE,
            "cron": "0 3 * * *",
            "input_template": "go",
            "target_repo": root.path(),
            "harness": "pi",
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let id = trigger["id"].as_str().expect("a Trigger").to_string();
    let fired: Value = client
        .post(format!("{}/triggers/{id}/fire", f.daemon.url()))
        .json(&json!({}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(fired["fired"], true, "{fired}");
    let run_id = fired["run_id"].as_str().expect("the fired Run").to_string();
    let first = f
        .control
        .runners
        .requests()
        .into_iter()
        .find(|r| r.run_id == run_id)
        .unwrap();
    assert_eq!(first.harness.as_deref(), Some("pi"));
}

#[tokio::test]
async fn the_affectation_carries_every_harness_the_pipeline_can_launch() {
    let root = tempfile::tempdir().unwrap();
    seed(
        PINNED_YAML,
        vec![
            ("free", "do it".to_string()),
            ("pinned", "do it".to_string()),
            ("custom", "do it".to_string()),
        ],
    )(root.path())
    .unwrap();
    let f = full_runners(root.path()).await;

    let inherited = post_run(&f, root.path(), json!({})).await;
    assert_eq!(asked_harness(&f, &inherited).as_deref(), Some("claude"));
    assert_eq!(
        asked_harnesses(&f, &inherited),
        ["claude", "opencode", "pi"],
        "the Run's harness first, then the pinned ones in name order"
    );

    // A harness the Run names and a node pins is named once.
    let named = post_run(&f, root.path(), json!({ "harness": "opencode" })).await;
    assert_eq!(asked_harnesses(&f, &named), ["opencode", "pi"]);

    // Asked again once a place may have freed: the same harnesses.
    f.control.runners.place_freed();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !f
        .control
        .runners
        .requests()
        .iter()
        .any(|r| r.waiting && r.run_id == inherited)
    {
        assert!(std::time::Instant::now() < deadline, "never asked again");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let again = f
        .control
        .runners
        .requests()
        .into_iter()
        .find(|r| r.waiting && r.run_id == inherited)
        .unwrap();
    assert_eq!(again.harnesses, ["claude", "opencode", "pi"]);

    // The journal a person reads while the daemon runs.
    let journal = f.daemon.get_json("/ext/test/runners/requests").await;
    let first = journal
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["run_id"] == inherited)
        .unwrap();
    assert_eq!(first["harnesses"], json!(["claude", "opencode", "pi"]));
}
