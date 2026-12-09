//! Layer 3a — CORE-497 (story CORE-485, ADR-0113): under `pi`, the turn end of an
//! interactive node declares its `turn_ended` wait, over a real daemon.
//!
//! The session runs through the tmux command seam (no real `pi`), but the
//! extension the daemon wrote beside the prompt is the one pi would load: the
//! test loads it with Node (type stripping) behind a stand-in `pi` whose `exec`
//! runs the real `pdo` binary with the session's `PDO_*` env, then fires
//! `agent_settled`, as pi does when nothing continues on its own.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::common::TestDaemon;
use crate::declared_wait::{
    create_run, get_json, git_init_with_commit, wait_node_status, wait_user,
};

const PIPELINE: &str = "pi-wait";
const PIPELINE_YAML: &str = r#"name: pi-wait
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: chat
    name: chat
    type: agent
    interactive: true
    pin_harness: pi
    isolated_worktree: false
    inputs:
      - name: task
    outputs:
      - name: result
    view: { x: 200, y: 60 }
  - id: plain
    name: plain
    type: agent
    pin_harness: pi
    isolated_worktree: false
    inputs:
      - name: task
    outputs:
      - name: result
    view: { x: 200, y: 200 }
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: chat, port: task }
  - source: { node: start, port: user_prompt }
    target: { node: plain, port: task }
  - source: { node: chat, port: result }
    target: { node: end, port: result }
"#;

/// The stand-in `pi`: loads the extension, records its handlers, runs `exec`
/// for real, then fires `agent_settled`.
const PI_STAND_IN: &str = r#"import { spawnSync } from "node:child_process";
import { pathToFileURL } from "node:url";
const mod = await import(pathToFileURL(process.argv[2]).href);
const handlers = {};
mod.default({
  on: (event, handler) => { handlers[event] = handler; },
  exec: async (command, args) => {
    const r = spawnSync(command, args, { encoding: "utf8" });
    console.log(`${command} ${args.join(" ")} -> ${r.status}`);
    return { code: r.status, stdout: r.stdout, stderr: r.stderr };
  },
});
await handlers["agent_settled"]();
"#;

fn seed(repo: &Path) -> anyhow::Result<()> {
    let pipelines = repo.join(".pdo").join("pipelines");
    let prompts = pipelines.join(format!("{PIPELINE}.prompts"));
    std::fs::create_dir_all(&prompts)?;
    std::fs::write(pipelines.join(format!("{PIPELINE}.yaml")), PIPELINE_YAML)?;
    std::fs::write(prompts.join("chat.md"), "You talk.\n")?;
    std::fs::write(prompts.join("plain.md"), "You work.\n")?;
    git_init_with_commit(repo)
}

fn extension_path(daemon: &TestDaemon, run_id: &str, node: &str) -> PathBuf {
    daemon
        .repo_root()
        .join(".pdo/runs")
        .join(run_id)
        .join("worktree/.pdo/prompts")
        .join(format!("{node}-iter-1.turn-end.ts"))
}

/// Fire `agent_settled` on the extension written for `node`, as pi would, the
/// real `pdo` first on the `PATH`; returns what the stand-in printed.
async fn settle(daemon: &TestDaemon, run_id: &str, node: &str) -> String {
    let extension = extension_path(daemon, run_id, node);
    let dir = tempfile::tempdir().unwrap();
    let stand_in = dir.path().join("pi.mjs");
    std::fs::write(&stand_in, PI_STAND_IN).unwrap();
    let pdo_dir = Path::new(env!("CARGO_BIN_EXE_pdo"))
        .parent()
        .unwrap()
        .to_path_buf();
    let path = format!(
        "{}:{}",
        pdo_dir.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let (url, run_id, node) = (daemon.url(), run_id.to_string(), node.to_string());
    let output = tokio::task::spawn_blocking(move || {
        Command::new("node")
            .args(["--experimental-strip-types", "--no-warnings"])
            .arg(&stand_in)
            .arg(&extension)
            .env("PATH", path)
            .env("PDO_RUN_ID", &run_id)
            .env("PDO_NODE_ID", &node)
            .env("PDO_NODE_ITER", "1")
            .env("PDO_DAEMON_URL", &url)
            .output()
            .expect("node runs the extension")
    })
    .await
    .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        output.status.success(),
        "stdout=\n{stdout}\nstderr=\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    stdout
}

/// The extension is written for the interactive pi node only (the setting off),
/// and its `agent_settled` declares the `turn_ended` wait.
#[tokio::test]
async fn the_pi_turn_end_declares_the_wait_of_an_interactive_node() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let run_id = create_run(&daemon, PIPELINE, None).await;
    wait_node_status(&daemon, &run_id, "chat", "running").await;
    wait_node_status(&daemon, &run_id, "plain", "running").await;

    assert_eq!(
        std::fs::read_to_string(extension_path(&daemon, &run_id, "chat")).unwrap(),
        pdo_harness::pi_session::TURN_END_WAIT_EXTENSION_TS
    );
    assert!(
        !extension_path(&daemon, &run_id, "plain").exists(),
        "a non-interactive node without auto-completion gets nothing"
    );

    let printed = settle(&daemon, &run_id, "chat").await;
    assert!(
        printed.contains("pdo wait-user --turn-ended -> 0"),
        "{printed}"
    );
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["status"], "awaiting_user");
    assert_eq!(run["nodes"]["chat"]["status"], "awaiting_user");
    assert_eq!(run["nodes"]["chat"]["awaiting"]["cause"], "turn_ended");
    assert_eq!(run["nodes"]["plain"]["status"], "running");

    // A second turn end refreshes the wait (CORE-495): same cause, the node
    // still waits, nothing lifted it in between.
    settle(&daemon, &run_id, "chat").await;
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["nodes"]["chat"]["status"], "awaiting_user");
    assert_eq!(run["nodes"]["chat"]["awaiting"]["cause"], "turn_ended");
    let events = get_json(&daemon, &format!("/runs/{run_id}/events")).await;
    let chat: Vec<_> = events
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["node_id"] == "chat")
        .map(|e| (e["kind"].as_str().unwrap(), e["payload"]["cause"].as_str()))
        .collect();
    assert_eq!(
        chat,
        [
            ("node_started", None),
            ("node_awaiting_user", Some("turn_ended")),
            ("node_awaiting_user", Some("turn_ended")),
        ],
        "{events:#}"
    );
}

/// A wait the agent declared itself stays over its turn end.
#[tokio::test]
async fn the_pi_turn_end_never_replaces_a_declared_wait() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let run_id = create_run(&daemon, PIPELINE, None).await;
    wait_node_status(&daemon, &run_id, "chat", "running").await;

    let (status, body) = wait_user(&daemon, &run_id, "chat", Some("Strip or card?")).await;
    assert_eq!(status, 200, "{body}");
    settle(&daemon, &run_id, "chat").await;
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["nodes"]["chat"]["awaiting"]["cause"], "declared");
    assert_eq!(run["awaiting_reason"], "Strip or card?");
}

/// With auto-completion on, the turn end tries `complete --auto` first, then
/// declares the wait: each outcome is swallowed, the second signal always runs.
#[tokio::test]
async fn the_auto_completion_comes_first_and_never_skips_the_wait() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let resp = reqwest::Client::new()
        .put(format!("{}/settings", daemon.url()))
        .json(&serde_json::json!({ "autocomplete_turn_end": true }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let run_id = create_run(&daemon, PIPELINE, None).await;
    wait_node_status(&daemon, &run_id, "chat", "running").await;
    wait_node_status(&daemon, &run_id, "plain", "running").await;
    assert_eq!(
        std::fs::read_to_string(extension_path(&daemon, &run_id, "plain")).unwrap(),
        pdo_harness::pi_session::TURN_END_EXTENSION_TS,
        "auto-completion arms a non-interactive node too"
    );

    let printed = settle(&daemon, &run_id, "chat").await;
    assert!(printed.contains("pdo complete --auto -> 3"), "{printed}");
    assert!(
        printed.contains("pdo wait-user --turn-ended -> 0"),
        "{printed}"
    );
    // The refused completion of an interactive node already waits on its user
    // (`completion_not_released`): the turn end never replaces it.
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["nodes"]["chat"]["status"], "awaiting_user");
    assert_eq!(
        run["nodes"]["chat"]["awaiting"]["cause"],
        "completion_not_released"
    );

    // On the non-interactive node, the refusal leaves it running: no wait.
    let printed = settle(&daemon, &run_id, "plain").await;
    assert!(printed.contains("pdo complete --auto -> 3"), "{printed}");
    assert!(
        printed.contains("pdo wait-user --turn-ended -> 0"),
        "{printed}"
    );
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["nodes"]["plain"]["status"], "running");
}
