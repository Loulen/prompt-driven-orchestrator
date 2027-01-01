//! The Point de reprise of a node on a Runner an extension provides
//! (ADR-0133): at its turn end, its work in progress is pushed on a hidden
//! ref of the Run's remote; when its Runner is lost, its relaunch on another
//! provided Runner starts from that ref, and resumes its conversation from
//! the daemon's mirror when it holds it, else restarts; the Run's end
//! deletes the ref.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use crate::common::flow::git;
use crate::common::TestDaemon;
use crate::provided_runner::{
    agent_fixture_with, create_run, fixture_of, run_state, runner_worktree, wait_for, wait_node,
    worktree, Fixture,
};
use crate::test_extension::runners::RUNNER;

/// The Runner a relaunch after the loss of [`RUNNER`] goes to.
pub(crate) const RUNNER_B: &str = "test-runner-b";

/// The agent session on a Runner. First: leaves an untracked file, then,
/// once the test says so (`ASK`), declares a wait and sits. Started again
/// where that file is (its Point de reprise restored): writes its output
/// from it and completes. Its outputs go to the Run's worktree, three levels
/// up from an isolated node's sub-worktree (`nodes/w/iter-1`).
const WORKS_THEN_ASKS: &str =
    "case \"$PWD\" in */nodes/w/iter-1) A=../../../worktree/.pdo/artifacts;; \
     *) A=.pdo/artifacts;; esac; \
     if [ -f untracked.txt ]; then \
     mkdir -p $A/w/iter-1/out; \
     printf 'resumed with %s\\n' \"$(cat untracked.txt)\" > $A/w/iter-1/out/output.md; \
     pdo complete; sleep 600; \
     else echo 'work in progress' > untracked.txt; \
     while [ ! -f ASK ]; do sleep 0.05; done; \
     pdo wait-user --message 'which colour?' --option blue --option green --multi; \
     sleep 600; fi";

pub(crate) fn on_two_runners(setup: &mut crate::test_extension::runners::RunnerSetup) {
    setup.tmux_cmd = Some(WORKS_THEN_ASKS.to_string());
    setup.completion_wait_ms = 1_500;
    setup.relaunch_to = Some(RUNNER_B.to_string());
}

async fn fixture() -> Fixture {
    agent_fixture_with(on_two_runners).await
}

/// The one-agent pipeline, its agent in a sub-worktree of its own.
pub(crate) const ISOLATED_YAML: &str = r#"name: two-on-runner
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
    isolated_worktree: true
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

fn remote(daemon: &TestDaemon) -> PathBuf {
    daemon.repo_root().join("remote.git")
}

/// A hidden ref of `w` on the remote, if any.
pub(crate) fn hidden_ref(daemon: &TestDaemon, run_id: &str) -> Option<String> {
    hidden_ref_named(daemon, &format!("refs/pdo/runs/{run_id}/w/*"))
}

/// The hidden ref `name` on the remote, if any.
pub(crate) fn hidden_ref_named(daemon: &TestDaemon, name: &str) -> Option<String> {
    let out = git(
        daemon.repo_root(),
        &["ls-remote", &remote(daemon).to_string_lossy(), name],
    );
    out.split_whitespace().next().map(String::from)
}

pub(crate) async fn until(what: &str, limit: Duration, done: impl Fn() -> bool) {
    let deadline = std::time::Instant::now() + limit;
    while !done() {
        assert!(
            std::time::Instant::now() < deadline,
            "timed out waiting for {what}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Where `claude` keeps the conversations of `clone` under the Runners' `$HOME`.
pub(crate) fn project_dir(f: &Fixture, clone: &Path) -> PathBuf {
    f.daemon
        .repo_root()
        .join("runner-home/.claude/projects")
        .join(pdo_harness::claude_transcript::encode_working_dir(clone))
}

/// `w` at work on [`RUNNER`] then waiting, its Point de reprise pushed;
/// with a conversation that holds a code word when `conversation`, relayed
/// to the daemon's mirror. Its clone there.
pub(crate) async fn waiting_with_its_resume_point(
    f: &Fixture,
    run_id: &str,
    conversation: bool,
) -> PathBuf {
    wait_node(&f.daemon, run_id, "w", "running").await;
    let clone = runner_worktree(&f.daemon, run_id).await;
    if conversation {
        holds_a_conversation(f, run_id, &clone).await;
    }
    asks_with_its_resume_point(f, run_id, &clone).await;
    if conversation {
        subagent_in_the_mirror(f, run_id).await;
    }
    clone
}

/// The annex conversation of `w` (its subagent) in the daemon's mirror: it
/// travels with the Point de reprise, written there once the push answers,
/// after the hidden ref is already visible on the remote.
async fn subagent_in_the_mirror(f: &Fixture, run_id: &str) {
    let sid = f.daemon.pinned_session_id(run_id, "w").await;
    let mirrored = f
        .daemon
        .repo_root()
        .join(".pdo/runs")
        .join(run_id)
        .join("transcripts")
        .join(pdo_harness::claude_transcript::encode_working_dir(
            &worktree(&f.daemon, run_id),
        ))
        .join(&sid)
        .join("subagents/agent-1.jsonl");
    until(
        "the subagent's conversation in the mirror",
        Duration::from_secs(20),
        || mirrored.is_file(),
    )
    .await;
}

/// `w`'s conversation on its Runner, in `clone`, holds a code word, relayed
/// to the daemon's mirror.
pub(crate) async fn holds_a_conversation(f: &Fixture, run_id: &str, clone: &Path) {
    let sid = f.daemon.pinned_session_id(run_id, "w").await;
    let project = project_dir(f, clone);
    std::fs::create_dir_all(project.join(&sid).join("subagents")).unwrap();
    std::fs::write(
        project.join(format!("{sid}.jsonl")),
        "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"the code word is AUBERGINE\"}}\n",
    )
    .unwrap();
    std::fs::write(project.join(&sid).join("subagents/agent-1.jsonl"), "{}\n").unwrap();
    let mirrored = f
        .daemon
        .repo_root()
        .join(".pdo/runs")
        .join(run_id)
        .join("transcripts")
        .join(pdo_harness::claude_transcript::encode_working_dir(
            &worktree(&f.daemon, run_id),
        ))
        .join(format!("{sid}.jsonl"));
    until(
        "the conversation in the mirror",
        Duration::from_secs(20),
        || std::fs::read_to_string(&mirrored).is_ok_and(|t| t.contains("AUBERGINE")),
    )
    .await;
}

/// `w`, told to ask (`ASK` in `clone`), waits; the Point de reprise of
/// that wait pushed (a newer one than any pushed before: a wait on its
/// harness's dialog at start pushed one already).
pub(crate) async fn asks_with_its_resume_point(f: &Fixture, run_id: &str, clone: &Path) {
    let before = hidden_ref(&f.daemon, run_id);
    std::fs::write(clone.join("ASK"), "").unwrap();
    wait_node(&f.daemon, run_id, "w", "awaiting_user").await;
    until(
        "the Point de reprise of its wait on the remote",
        Duration::from_secs(20),
        || {
            let now = hidden_ref(&f.daemon, run_id);
            now.is_some() && now != before
        },
    )
    .await;
}

/// [`RUNNER`] killed, `w` interrupted as lost; the conversation gone with
/// the machine.
pub(crate) async fn lose_the_runner(f: &Fixture, run_id: &str, clone: &Path) {
    f.control.runners.kill(RUNNER);
    let run = wait_for(
        &f.daemon,
        run_id,
        "w interrupted",
        Duration::from_secs(30),
        |r| r["nodes"]["w"]["status"] == "interrupted",
    )
    .await;
    assert!(
        run["nodes"]["w"]["failure_reason"]
            .as_str()
            .is_some_and(|r| r.starts_with("runner_lost: ")),
        "{run:#}"
    );
    let _ = std::fs::remove_dir_all(project_dir(f, clone));
}

pub(crate) async fn post(daemon: &TestDaemon, path: &str, body: Value) -> Value {
    let resp = reqwest::Client::new()
        .post(format!("{}{path}", daemon.url()))
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = resp.status();
    let body: Value = resp.json().await.unwrap_or(Value::Null);
    assert!(status.is_success(), "{status}: {body}");
    body
}

/// Until the Run completes; `w`'s output in the mirror.
pub(crate) async fn completes(f: &Fixture, run_id: &str) -> String {
    let run = wait_for(
        &f.daemon,
        run_id,
        "the Run to end",
        Duration::from_secs(60),
        |r| r["status"] == "completed" || r["status"] == "failed",
    )
    .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    std::fs::read_to_string(
        worktree(&f.daemon, run_id).join(".pdo/artifacts/w/iter-1/out/output.md"),
    )
    .unwrap()
}

#[tokio::test]
async fn a_node_relaunched_after_its_runner_was_lost_resumes_its_conversation_and_work_elsewhere() {
    let f = fixture().await;
    let run_id = create_run(&f.daemon).await;
    let clone = waiting_with_its_resume_point(&f, &run_id, true).await;
    let sid = f.daemon.pinned_session_id(&run_id, "w").await;
    lose_the_runner(&f, &run_id, &clone).await;

    // « Relaunch node »: the core's retry.
    let body = post(
        &f.daemon,
        &format!("/runs/{run_id}/nodes/w/retry"),
        json!({}),
    )
    .await;
    assert_eq!(body["mechanism"], "reattach", "{body}");
    assert_eq!(body["iter"], 1, "the same iteration resumes: {body}");

    let run = wait_node(&f.daemon, &run_id, "w", "running").await;
    assert_eq!(run["runner"], RUNNER_B, "{run:#}");
    let on_b = runner_worktree(&f.daemon, &run_id).await;
    assert_ne!(on_b, clone);
    assert!(
        on_b.join("untracked.txt").is_file(),
        "its Point de reprise restored on B: {:?}",
        std::fs::read_dir(&on_b)
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect::<Vec<_>>()
    );
    // The conversation, from the mirror, where `claude` reads it for B's
    // clone, with its subagents; the same session id.
    let project = project_dir(&f, &on_b);
    let conversation = std::fs::read_to_string(project.join(format!("{sid}.jsonl"))).unwrap();
    assert!(conversation.contains("AUBERGINE"), "{conversation}");
    assert!(project.join(&sid).join("subagents/agent-1.jsonl").is_file());
    assert_eq!(f.daemon.pinned_session_id(&run_id, "w").await, sid);
    // What the resumed agent reads first.
    let first = std::fs::read_to_string(on_b.join(".pdo/prompts/w-iter-1.resume.md")).unwrap();
    assert!(first.contains("was lost"), "{first}");
    assert!(first.contains("last command may have been cut"), "{first}");

    // The untracked file of its last turn end came back with its Point de
    // reprise.
    assert_eq!(
        completes(&f, &run_id).await,
        "resumed with work in progress\n"
    );
    until("the hidden ref deleted", Duration::from_secs(20), || {
        hidden_ref(&f.daemon, &run_id).is_none()
    })
    .await;
}

#[tokio::test]
async fn a_node_whose_conversation_the_daemon_does_not_hold_restarts_from_its_point_de_reprise() {
    let f = fixture().await;
    let run_id = create_run(&f.daemon).await;
    let clone = waiting_with_its_resume_point(&f, &run_id, false).await;
    lose_the_runner(&f, &run_id, &clone).await;

    let body = post(
        &f.daemon,
        &format!("/runs/{run_id}/commands"),
        json!({ "kind": "recover_node", "node_id": "w", "iter": 1 }),
    )
    .await;
    assert_eq!(body["mechanism"], "restart_with_artifacts", "{body}");
    assert!(
        body["reason"]
            .as_str()
            .is_some_and(|r| r.starts_with("conversation absent from the daemon")),
        "{body}"
    );
    assert_eq!(
        completes(&f, &run_id).await,
        "resumed with work in progress\n"
    );
}

#[tokio::test]
async fn an_isolated_node_restarts_in_its_sub_worktree_from_its_own_point_de_reprise() {
    let f = fixture_of(
        ISOLATED_YAML,
        vec![("w", "do it".to_string())],
        on_two_runners,
    )
    .await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let run = run_state(&f.daemon, &run_id).await;
    let sub = pdo_workspace::domain::worktree_layout::sub_worktree_path(
        Path::new(run["runner_workspace"].as_str().unwrap()),
        &run_id,
        "w",
        1,
    );
    until(
        "w at work in its sub-worktree",
        Duration::from_secs(20),
        || sub.join("untracked.txt").is_file(),
    )
    .await;
    std::fs::write(sub.join("ASK"), "").unwrap();
    wait_node(&f.daemon, &run_id, "w", "awaiting_user").await;
    // One ref per isolated iteration.
    let own = format!("refs/pdo/runs/{run_id}/w/1");
    until(
        "the Point de reprise of its iteration",
        Duration::from_secs(20),
        || hidden_ref_named(&f.daemon, &own).is_some(),
    )
    .await;
    lose_the_runner(&f, &run_id, &sub).await;

    let body = post(
        &f.daemon,
        &format!("/runs/{run_id}/commands"),
        json!({ "kind": "recover_node", "node_id": "w", "iter": 1 }),
    )
    .await;
    assert_eq!(body["mechanism"], "restart_with_artifacts", "{body}");
    assert_eq!(
        completes(&f, &run_id).await,
        "resumed with work in progress\n"
    );
}

/// `rel` under `w`'s first iteration (its port folders), in `worktree`.
fn output_of(worktree: &Path, rel: &str) -> PathBuf {
    worktree.join(".pdo/artifacts/w/iter-1").join(rel)
}

#[tokio::test]
async fn the_outputs_written_before_the_runner_was_lost_come_back_with_the_relaunch() {
    let f = fixture().await;
    let run_id = create_run(&f.daemon).await;
    let clone = waiting_with_its_resume_point(&f, &run_id, true).await;
    let mirror = worktree(&f.daemon, &run_id);

    // While it waits, `w` has written outputs on A, in `out/` and in an
    // image port's folder: relayed at its beat.
    let shot: Vec<u8> = (0..=255u8).cycle().take(70_000).collect();
    for (rel, bytes) in [
        ("shots/shot.png", shot.as_slice()),
        ("out/draft.md", b"the code word is PANAIS\n".as_slice()),
        ("out/old.md", b"to be removed\n".as_slice()),
    ] {
        let path = output_of(&clone, rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    until(
        "the outputs in the daemon's mirror",
        Duration::from_secs(20),
        || {
            std::fs::read(output_of(&mirror, "shots/shot.png")).is_ok_and(|b| b == shot)
                && output_of(&mirror, "out/old.md").is_file()
        },
    )
    .await;
    // One the agent removes before the loss leaves the mirror too.
    std::fs::remove_file(output_of(&clone, "out/old.md")).unwrap();
    until(
        "the removed output out of the mirror",
        Duration::from_secs(20),
        || !output_of(&mirror, "out/old.md").exists(),
    )
    .await;
    lose_the_runner(&f, &run_id, &clone).await;

    post(
        &f.daemon,
        &format!("/runs/{run_id}/nodes/w/retry"),
        json!({}),
    )
    .await;
    let run = wait_node(&f.daemon, &run_id, "w", "running").await;
    assert_eq!(run["runner"], RUNNER_B, "{run:#}");
    let on_b = runner_worktree(&f.daemon, &run_id).await;
    assert_ne!(on_b, clone);
    assert_eq!(
        std::fs::read(output_of(&on_b, "shots/shot.png")).unwrap(),
        shot
    );
    assert_eq!(
        std::fs::read_to_string(output_of(&on_b, "out/draft.md")).unwrap(),
        "the code word is PANAIS\n"
    );
    assert!(!output_of(&on_b, "out/old.md").exists());
    let first = std::fs::read_to_string(on_b.join(".pdo/prompts/w-iter-1.resume.md")).unwrap();
    assert!(first.contains("as last relayed"), "{first}");

    assert_eq!(
        completes(&f, &run_id).await,
        "resumed with work in progress\n"
    );
    // The completion carried them: the mirror holds what B held.
    assert_eq!(
        std::fs::read(output_of(&mirror, "shots/shot.png")).unwrap(),
        shot
    );
    assert!(!output_of(&mirror, "out/old.md").exists());
}
