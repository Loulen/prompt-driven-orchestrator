//! A Run on a Runner an extension provides (CORE-388, API 0.41): the test
//! extension's Runner is `pdo runner` in another process, linked over a local
//! socket, which clones the Run from a bare remote and pushes after every
//! node.
//!
//! - a two-node pipeline runs there: the Run is assigned (`RunAssigned`), each
//!   node's commit is pushed to the remote, the outputs reach the daemon's
//!   mirror, the Run completes;
//! - the agent's calls are relayed: `pdo complete`, `pdo wait-user`, `pdo ext`,
//!   with their exit codes;
//! - a completion asked while the link is cut is applied once, after;
//! - the terminal of a node there is typed into and read through the PTY
//!   bridge;
//! - a Runner killed mid-node interrupts it (`runner_lost`); its relaunch runs
//!   on the embedded Runner from the last pushed commit and the Run completes;
//! - a Run of a repository without a remote stays on the embedded Runner.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::common::flow::git;
use crate::common::{ensure_pdo_on_path, TestDaemon};
use crate::test_extension::runners::{RunnerSetup, RUNNER, RUNNER_NAME};
use crate::test_extension::{Control, Refusal, TestExtension};

pub(crate) const PIPELINE: &str = "two-on-runner";

/// `start → a → b → end`, both scripts.
pub(crate) const YAML: &str = r#"name: two-on-runner
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: a
    name: a
    type: script
    outputs:
      - name: out
  - id: b
    name: b
    type: script
    outputs:
      - name: out
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: a, port: in }
  - source: { node: a, port: out }
    target: { node: b, port: in }
  - source: { node: b, port: out }
    target: { node: end, port: result }
"#;

/// `start → w → end`, `w` an agent.
pub(crate) const AGENT_YAML: &str = r#"name: two-on-runner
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

/// A script writing a tracked file (its commit) and its output.
pub(crate) fn script(node: &str) -> String {
    format!(
        "#!/usr/bin/env bash\nset -euo pipefail\n\
         echo '{node} was here' > {node}.txt\n\
         printf 'output of {node} on %s\\n' \"$(pwd)\" > \"$PDO_OUTPUT_OUT\"\n"
    )
}

/// The repository, its bare `origin`, the pipeline and its prompts.
pub(crate) fn seed(
    yaml: &'static str,
    prompts: Vec<(&'static str, String)>,
) -> impl FnOnce(&Path) -> anyhow::Result<()> {
    move |repo: &Path| {
        let dir = repo.join(".pdo").join("pipelines");
        std::fs::create_dir_all(dir.join(format!("{PIPELINE}.prompts")))?;
        std::fs::write(dir.join(format!("{PIPELINE}.yaml")), yaml)?;
        for (node, body) in prompts {
            std::fs::write(dir.join(format!("{PIPELINE}.prompts/{node}.md")), body)?;
        }
        git(repo, &["init", "-q", "-b", "main"]);
        git(repo, &["config", "user.email", "test@example.com"]);
        git(repo, &["config", "user.name", "Test"]);
        git(repo, &["config", "commit.gpgsign", "false"]);
        std::fs::write(
            repo.join(".gitignore"),
            ".pdo/runs/\nremote.git/\nrunner-*/\nhome/\n",
        )?;
        git(repo, &["add", "."]);
        git(repo, &["commit", "-q", "-m", "init"]);
        let bare = repo.join("remote.git");
        git(repo, &["init", "-q", "--bare", &bare.to_string_lossy()]);
        git(repo, &["remote", "add", "origin", &bare.to_string_lossy()]);
        git(repo, &["push", "-q", "origin", "main"]);
        Ok(())
    }
}

pub(crate) struct Fixture {
    pub(crate) daemon: TestDaemon,
    pub(crate) control: Control,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.control.runners.stop_all();
    }
}

/// The two-script pipeline on the test extension's Runner.
pub(crate) async fn fixture(scripts: [String; 2], tweak: impl FnOnce(&mut RunnerSetup)) -> Fixture {
    let [a, b] = scripts;
    fixture_of(YAML, vec![("a", a), ("b", b)], tweak).await
}

/// The one-agent pipeline on the test extension's Runner, whose sessions run
/// `tail` there.
pub(crate) async fn agent_fixture(tail: &str) -> Fixture {
    agent_fixture_in(false, tail).await
}

/// [`agent_fixture`] on a nested daemon (`PDO_DAEMON_NO_CLEANUP=1`), the
/// throwaway daemon of an agentic test.
pub(crate) async fn nested_agent_fixture(tail: &str) -> Fixture {
    agent_fixture_in(true, tail).await
}

async fn agent_fixture_in(nested_daemon: bool, tail: &str) -> Fixture {
    let tail = tail.to_string();
    fixture_in(
        nested_daemon,
        AGENT_YAML,
        vec![("w", "do it".to_string())],
        |setup| {
            setup.tmux_cmd = Some(tail);
            setup.completion_wait_ms = 1_500;
        },
    )
    .await
}

/// The one-agent pipeline on the test extension's Runner, set up by `tweak`.
pub(crate) async fn agent_fixture_with(tweak: impl FnOnce(&mut RunnerSetup)) -> Fixture {
    fixture_of(AGENT_YAML, vec![("w", "do it".to_string())], tweak).await
}

pub(crate) async fn fixture_of(
    yaml: &'static str,
    prompts: Vec<(&'static str, String)>,
    tweak: impl FnOnce(&mut RunnerSetup),
) -> Fixture {
    fixture_in(false, yaml, prompts, tweak).await
}

async fn fixture_in(
    nested_daemon: bool,
    yaml: &'static str,
    prompts: Vec<(&'static str, String)>,
    tweak: impl FnOnce(&mut RunnerSetup),
) -> Fixture {
    ensure_pdo_on_path();
    let (extension, control) = TestExtension::new(Refusal::Nothing);
    let (seeded, extensions) = (seed(yaml, prompts), extension.boxed());
    let daemon = if nested_daemon {
        TestDaemon::spawn_nested_with_extensions(seeded, extensions).await
    } else {
        TestDaemon::spawn_with_extensions(seeded, extensions).await
    }
    .unwrap();
    let mut setup = RunnerSetup::under(daemon.repo_root());
    tweak(&mut setup);
    control.runners.enable(setup);
    Fixture { daemon, control }
}

pub(crate) async fn create_run(daemon: &TestDaemon) -> String {
    let resp = reqwest::Client::new()
        .post(format!("{}/runs", daemon.url()))
        .json(&json!({
            "pipeline": PIPELINE,
            "input": "hello",
            "target_repo": daemon.target_repo(),
        }))
        .send()
        .await
        .unwrap();
    let status = resp.status();
    let body: Value = resp.json().await.unwrap();
    assert_eq!(status, 201, "POST /runs: {body}");
    body["run_id"].as_str().unwrap().to_string()
}

pub(crate) async fn run_state(daemon: &TestDaemon, run_id: &str) -> Value {
    daemon.get_json(&format!("/runs/{run_id}")).await
}

/// Poll the Run until `done` says so, or fail with its last state.
pub(crate) async fn wait_for(
    daemon: &TestDaemon,
    run_id: &str,
    what: &str,
    limit: Duration,
    done: impl Fn(&Value) -> bool,
) -> Value {
    let deadline = Instant::now() + limit;
    loop {
        let run = run_state(daemon, run_id).await;
        if done(&run) {
            return run;
        }
        if Instant::now() > deadline {
            panic!("timed out waiting for {what}; run: {run:#}");
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

pub(crate) async fn events(daemon: &TestDaemon, run_id: &str) -> Vec<Value> {
    let events = daemon.get_json(&format!("/runs/{run_id}/events")).await;
    events
        .as_array()
        .cloned()
        .or_else(|| events["events"].as_array().cloned())
        .unwrap_or_default()
}

pub(crate) fn remote_branch(repo: &Path, run_id: &str) -> Option<String> {
    let out = git(
        repo,
        &[
            "ls-remote",
            &repo.join("remote.git").to_string_lossy(),
            &format!("refs/heads/pdo/run-{run_id}"),
        ],
    );
    out.split_whitespace().next().map(String::from)
}

pub(crate) fn worktree(daemon: &TestDaemon, run_id: &str) -> PathBuf {
    daemon
        .repo_root()
        .join(".pdo/runs")
        .join(run_id)
        .join("worktree")
}

/// The Run's worktree in the Runner's clone.
pub(crate) async fn runner_worktree(daemon: &TestDaemon, run_id: &str) -> PathBuf {
    let run = run_state(daemon, run_id).await;
    let root = run["runner_workspace"]
        .as_str()
        .unwrap_or_else(|| panic!("the Run is cloned nowhere: {run:#}"));
    PathBuf::from(root)
        .join(".pdo/runs")
        .join(run_id)
        .join("worktree")
}

/// Until node `node` has started (`running`, or already `awaiting_user`),
/// within a minute: the start of a provided Runner (this test binary run
/// again, slow to load on a busy machine) and the clone come first. A test
/// that measures what happens « within seconds » of the start counts from
/// here, not from the Run's creation.
pub(crate) async fn wait_started(daemon: &TestDaemon, run_id: &str, node: &str) -> Value {
    wait_for(
        daemon,
        run_id,
        &format!("{node} started"),
        Duration::from_secs(60),
        |r| {
            r["nodes"][node]["status"] == "running" || r["nodes"][node]["status"] == "awaiting_user"
        },
    )
    .await
}

/// Until node `node` is `status`.
pub(crate) async fn wait_node(
    daemon: &TestDaemon,
    run_id: &str,
    node: &str,
    status: &str,
) -> Value {
    wait_for(
        daemon,
        run_id,
        &format!("{node} {status}"),
        Duration::from_secs(60),
        |r| r["nodes"][node]["status"] == status,
    )
    .await
}

#[tokio::test]
async fn a_two_node_run_on_a_provided_runner_is_cloned_pushed_mirrored_and_completes() {
    let f = fixture([script("a"), script("b")], |_| {}).await;
    let run_id = create_run(&f.daemon).await;
    let run = wait_for(
        &f.daemon,
        &run_id,
        "the Run to complete",
        Duration::from_secs(90),
        |r| r["status"] == "completed" || r["status"] == "failed",
    )
    .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    assert_eq!(run["runner"], RUNNER, "the Run says where it ran: {run:#}");
    assert_eq!(
        run["runner_name"], RUNNER_NAME,
        "and names it as its provider does: {run:#}"
    );

    // Assigned, once, to the provided Runner, cloned under its root.
    let assigned: Vec<Value> = events(&f.daemon, &run_id)
        .await
        .into_iter()
        .filter(|e| e["kind"] == "run_assigned")
        .collect();
    assert_eq!(assigned.len(), 1, "{assigned:#?}");
    assert_eq!(assigned[0]["payload"]["runner"], RUNNER);
    assert_eq!(assigned[0]["payload"]["runner_name"], RUNNER_NAME);
    let workspace = assigned[0]["payload"]["workspace_root"].as_str().unwrap();
    assert!(
        workspace.contains("runner-root"),
        "cloned under the Runner's root: {workspace}"
    );
    let request = &f.control.runners.requests()[0];
    assert_eq!(request.run_id, run_id);
    assert!(!request.sandboxed);

    // Each node committed in the clone and pushed; the mirror followed.
    let pushed = remote_branch(f.daemon.repo_root(), &run_id).expect("the Run's branch pushed");
    let mirror = worktree(&f.daemon, &run_id);
    assert_eq!(git(&mirror, &["rev-parse", "HEAD"]), pushed);
    let log = git(&mirror, &["log", "--format=%s", "-3"]);
    assert!(
        log.contains("a iter-1") && log.contains("b iter-1"),
        "{log}"
    );
    assert_eq!(
        std::fs::read_to_string(mirror.join("b.txt")).unwrap(),
        "b was here\n"
    );

    // The outputs reached the mirror, written on the Runner's disk.
    let output =
        std::fs::read_to_string(mirror.join(".pdo/artifacts/b/iter-1/out/output.md")).unwrap();
    assert!(output.contains("runner-root"), "ran in the clone: {output}");
    assert!(!output.contains(&mirror.to_string_lossy().to_string()));

    // The prompt the session read is readable from the daemon, and the
    // journal's preview names the Runner's paths, as the session saw them.
    let prompt = reqwest::get(format!(
        "{}/runs/{run_id}/nodes/b/prompt?iter=1",
        f.daemon.url()
    ))
    .await
    .unwrap();
    assert_eq!(prompt.status(), 200, "the prompt of a node on the Runner");
    assert_eq!(prompt.text().await.unwrap(), script("b"));
    let started = events(&f.daemon, &run_id)
        .await
        .into_iter()
        .find(|e| e["kind"] == "node_started" && e["node_id"] == "b")
        .expect("b started");
    let preview = started["payload"]["prompt_preview"].as_str().unwrap();
    let daemon_runs = f.daemon.repo_root().join(".pdo/runs");
    assert!(preview.contains("runner-root"), "{preview}");
    assert!(
        !preview.contains(&daemon_runs.to_string_lossy().to_string()),
        "no path of the daemon in the preview: {preview}"
    );
}

#[tokio::test]
async fn a_repository_without_a_remote_stays_on_the_embedded_runner() {
    let f = fixture([script("a"), script("b")], |_| {}).await;
    git(f.daemon.repo_root(), &["remote", "remove", "origin"]);
    let run_id = create_run(&f.daemon).await;
    let run = wait_for(
        &f.daemon,
        &run_id,
        "the Run to complete",
        Duration::from_secs(60),
        |r| r["status"] == "completed" || r["status"] == "failed",
    )
    .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    assert!(run.get("runner").is_none(), "{run:#}");
    assert!(events(&f.daemon, &run_id)
        .await
        .iter()
        .all(|e| e["kind"] != "run_assigned"));
}

/// `b` waits for ever on the Runner, and finishes at once anywhere else.
fn stuck_on_the_runner(node: &str) -> String {
    format!(
        "#!/usr/bin/env bash\nset -euo pipefail\n\
         case \"$(pwd)\" in *runner-root*) sleep 600;; esac\n\
         echo '{node} was here' > {node}.txt\n\
         printf 'output of {node} on %s\\n' \"$(pwd)\" > \"$PDO_OUTPUT_OUT\"\n"
    )
}

#[tokio::test]
async fn a_runner_lost_mid_node_interrupts_it_and_its_relaunch_restarts_from_the_last_pushed_commit(
) {
    let f = fixture([script("a"), stuck_on_the_runner("b")], |_| {}).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "a", "completed").await;
    wait_node(&f.daemon, &run_id, "b", "running").await;
    let pushed = remote_branch(f.daemon.repo_root(), &run_id).expect("a's commit pushed");

    f.control.runners.kill(RUNNER);
    let run = wait_for(
        &f.daemon,
        &run_id,
        "b interrupted",
        Duration::from_secs(30),
        |r| r["nodes"]["b"]["status"] == "interrupted",
    )
    .await;
    let reason = run["nodes"]["b"]["failure_reason"]
        .as_str()
        .unwrap_or_default();
    assert!(reason.starts_with("runner_lost: "), "{run:#}");
    assert_eq!(run["awaiting_reason_code"], "runner_lost", "{run:#}");

    let resp = reqwest::Client::new()
        .post(format!("{}/runs/{run_id}/commands", f.daemon.url()))
        .json(&json!({ "kind": "recover_node", "node_id": "b", "iter": 1 }))
        .send()
        .await
        .unwrap();
    let status = resp.status();
    let body: Value = resp.json().await.unwrap_or(Value::Null);
    assert!(status.is_success(), "{status}: {body}");
    assert_eq!(body["mechanism"], "restart_with_artifacts", "{body}");
    // Its conversation stayed on the lost Runner: said, never resumed.
    assert!(
        body["reason"]
            .as_str()
            .is_some_and(|r| r.starts_with("the conversation stayed on the Runner that was lost")),
        "{body}"
    );

    let run = wait_for(
        &f.daemon,
        &run_id,
        "the Run to complete",
        Duration::from_secs(60),
        |r| r["status"] == "completed" || r["status"] == "failed",
    )
    .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    assert!(
        run.get("runner").is_none(),
        "back on the embedded Runner: {run:#}"
    );

    // Asked again, as a relaunch of the lost Runner; recorded.
    let last = f.control.runners.requests().last().cloned().unwrap();
    assert_eq!(last.relaunch_of.unwrap().as_str(), RUNNER);
    // With the harness the Run runs on, as at its creation (CORE-432).
    assert_eq!(last.harness.as_deref(), Some("claude"));
    // And the nodes of each other harness, as at its creation (API 0.51).
    let first = f.control.runners.requests().first().cloned().unwrap();
    assert_eq!(last.harness_nodes, first.harness_nodes);
    let assigned: Vec<Value> = events(&f.daemon, &run_id)
        .await
        .into_iter()
        .filter(|e| e["kind"] == "run_assigned")
        .collect();
    assert_eq!(
        assigned.len(),
        3,
        "assigned, lost, relaunched: {assigned:#?}"
    );
    assert_eq!(assigned[1]["payload"]["runner"], RUNNER);
    assert!(assigned[1]["payload"]["lost"].is_string());
    assert_eq!(assigned[2]["payload"]["runner"], Value::Null);
    assert_eq!(assigned[2]["payload"]["relaunch_of"], RUNNER);

    // b ran in the mirror, on top of the commit the lost Runner pushed.
    let mirror = worktree(&f.daemon, &run_id);
    assert_eq!(git(&mirror, &["rev-parse", "HEAD~1"]), pushed);
    let output =
        std::fs::read_to_string(mirror.join(".pdo/artifacts/b/iter-1/out/output.md")).unwrap();
    assert!(!output.contains("runner-root"), "{output}");
}
