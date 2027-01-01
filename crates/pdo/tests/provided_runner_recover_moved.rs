//! `recover_node` of a node interrupted by the death of its session, whose
//! Run then left its Runner, set aside by a person or by a Drain (ADR-0133),
//! and resumed on another one (CORE-737): the daemon's mirror holds its
//! conversation, the recovery resumes it there.

use std::path::{Path, PathBuf};
use std::time::Duration;

use pdo_harness::claude_transcript::encode_working_dir;
use serde_json::{json, Value};

use crate::provided_runner::{
    create_run, events, fixture_of, run_state, wait_for, wait_node, Fixture, AGENT_YAML,
};
use crate::provided_runner_first_report::logged;
use crate::provided_runner_resume_point::{post, until, ISOLATED_YAML, RUNNER_B};
use crate::test_extension::runners::{RUNNER, RUNNER_NAME};

/// `start → w` and `start → x` at once, then `z` from both, then `end`.
const SIDE_BY_SIDE_YAML: &str = r#"name: two-on-runner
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
  - id: x
    name: x
    type: agent
    outputs:
      - name: out
  - id: z
    name: z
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
  - source: { node: start, port: user_prompt }
    target: { node: x, port: in }
  - source: { node: w, port: out }
    target: { node: z, port: w }
  - source: { node: x, port: out }
    target: { node: z, port: x }
  - source: { node: z, port: out }
    target: { node: end, port: result }
"#;

/// `x` waits for a person; `w` works until its session is told to die.
const TAIL: &str = "case $PDO_NODE_ID in \
     x) pdo wait-user --message 'which colour?'; sleep 600;; \
     *) echo 'work in progress' > untracked.txt; \
        while [ ! -f DIE ]; do sleep 0.05; done; rm -f DIE; exit 3;; esac";

async fn fixture(yaml: &'static str, resume_to: Option<&str>) -> Fixture {
    logged();
    let mut prompts = vec![("w", "do it".to_string())];
    if yaml == SIDE_BY_SIDE_YAML {
        prompts.push(("x", "ask".to_string()));
        prompts.push(("z", "join".to_string()));
    }
    fixture_of(yaml, prompts, |setup| {
        setup.tmux_cmd = Some(TAIL.to_string());
        setup.completion_wait_ms = 1_500;
        setup.resume_to = resume_to.map(String::from);
    })
    .await
}

/// The working directory of `w` in the clone of the Run at `root`: the Run's
/// worktree, or its sub-worktree when it is `isolated`.
pub(crate) fn working_dir(root: &Path, run_id: &str, isolated: bool) -> PathBuf {
    if isolated {
        pdo_workspace::domain::worktree_layout::sub_worktree_path(root, run_id, "w", 1)
    } else {
        pdo_workspace::domain::worktree_layout::worktree_dir_for_run(root, run_id)
    }
}

/// Where `w` works on the Runner its Run is on.
pub(crate) async fn dir_on_runner(f: &Fixture, run_id: &str, isolated: bool) -> PathBuf {
    let run = run_state(&f.daemon, run_id).await;
    working_dir(
        Path::new(run["runner_workspace"].as_str().unwrap()),
        run_id,
        isolated,
    )
}

/// Where the conversation `sid` of a session run in `dir` is on a Runner.
fn on_runner(f: &Fixture, dir: &Path, sid: &str) -> PathBuf {
    f.daemon
        .repo_root()
        .join("runner-home/.claude/projects")
        .join(encode_working_dir(dir))
        .join(format!("{sid}.jsonl"))
}

/// Where it is in the daemon's mirror.
fn in_mirror(f: &Fixture, run_id: &str, isolated: bool, sid: &str) -> PathBuf {
    let root = f.daemon.repo_root();
    root.join(".pdo/runs")
        .join(run_id)
        .join("transcripts")
        .join(encode_working_dir(&working_dir(root, run_id, isolated)))
        .join(format!("{sid}.jsonl"))
}

fn holds_the_code_word(path: &Path) -> bool {
    std::fs::read_to_string(path).is_ok_and(|text| text.contains("AUBERGINE"))
}

/// `node` at work with a conversation, on its Runner and in the mirror.
pub(crate) async fn converses(f: &Fixture, run_id: &str, node: &str, isolated: bool) {
    let sid = f.daemon.pinned_session_id(run_id, node).await;
    let path = on_runner(f, &dir_on_runner(f, run_id, isolated).await, &sid);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let line = json!({
        "type": "user",
        "message": { "role": "user", "content": "the code word is AUBERGINE" },
    });
    std::fs::write(&path, format!("{line}\n")).unwrap();
    let mirrored = in_mirror(f, run_id, isolated, &sid);
    until(
        "the conversation in the mirror",
        Duration::from_secs(20),
        || holds_the_code_word(&mirrored),
    )
    .await;
}

/// `w` at work with a conversation, then dead with its session, `interrupted`.
/// Where it worked.
async fn interrupted(f: &Fixture, run_id: &str, isolated: bool) -> PathBuf {
    wait_node(&f.daemon, run_id, "w", "running").await;
    died_with_a_conversation(f, run_id, isolated).await
}

/// `w`, whose session is alive, given a conversation, then dead with its
/// session, `interrupted`. Where it worked.
async fn died_with_a_conversation(f: &Fixture, run_id: &str, isolated: bool) -> PathBuf {
    converses(f, run_id, "w", isolated).await;
    let dir = dir_on_runner(f, run_id, isolated).await;
    std::fs::write(dir.join("DIE"), "").unwrap();
    let run = wait_node(&f.daemon, run_id, "w", "interrupted").await;
    let reason = run["nodes"]["w"]["failure_reason"].as_str().unwrap_or("");
    assert!(reason.starts_with("session_died: "), "{run:#}");
    dir
}

/// Until the Reprise of the Run is done; the Runner it is on.
async fn resumed_on(f: &Fixture, run_id: &str) -> String {
    let limit = Duration::from_secs(60);
    let run = wait_for(&f.daemon, run_id, "the Reprise done", limit, |r| {
        r["last_resume"].is_object() && r["set_aside"].is_null()
    })
    .await;
    assert_eq!(run["nodes"]["w"]["status"], "interrupted", "{run:#}");
    run["runner"].as_str().unwrap_or_default().to_string()
}

/// `recover_node` of `w`: its status and what it answers.
async fn recover(f: &Fixture, run_id: &str) -> (u16, String) {
    let resp = reqwest::Client::new()
        .post(format!("{}/runs/{run_id}/commands", f.daemon.url()))
        .json(&json!({ "kind": "recover_node", "node_id": "w", "iter": 1 }))
        .send()
        .await
        .unwrap();
    (resp.status().as_u16(), resp.text().await.unwrap())
}

/// Recover `w`: resumed with its conversation, or this fails with the answer,
/// where the conversation is, and the Run's journal since the death. What its
/// agent read first, if anything.
async fn recover_resumes(f: &Fixture, run_id: &str, isolated: bool) -> Option<String> {
    let sid = f.daemon.pinned_session_id(run_id, "w").await;
    let dir = dir_on_runner(f, run_id, isolated).await;
    let before = json!({
        "runner": run_state(&f.daemon, run_id).await["runner"],
        "conversation": sid,
        "in the daemon's mirror": holds_the_code_word(&in_mirror(f, run_id, isolated, &sid)),
        "on the Runner of the Run": holds_the_code_word(&on_runner(f, &dir, &sid)),
        "untracked.txt in its clone": dir.join("untracked.txt").is_file(),
    });
    let (status, text) = recover(f, run_id).await;
    let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let log = events(&f.daemon, run_id).await;
    let since = log
        .iter()
        .position(|e| e["kind"] == "node_interrupted")
        .unwrap_or_default();
    let journal: Vec<String> = log[since..]
        .iter()
        .map(|e| {
            let (kind, node) = (&e["kind"], &e["node_id"]);
            format!("  {} {kind} {node} {}", e["ts"], e["payload"])
        })
        .collect();
    let told = format!(
        "before the recover: {before:#}\nrecover answered {status}: {text}\nsession id now: {}\n\
         in the mirror after: {}\njournal:\n{}",
        f.daemon.pinned_session_id(run_id, "w").await,
        holds_the_code_word(&in_mirror(f, run_id, isolated, &sid)),
        journal.join("\n")
    );
    eprintln!("=== {told}");
    assert_eq!(before["in the daemon's mirror"], true, "{told}");
    assert_eq!(status, 200, "{told}");
    assert_eq!(
        body["mechanism"], "reattach",
        "the conversation the mirror holds is not resumed: {told}"
    );
    assert!(body["reason"].is_null(), "{told}");
    assert_eq!(
        f.daemon.pinned_session_id(run_id, "w").await,
        sid,
        "the same session: {told}"
    );
    assert!(
        holds_the_code_word(&on_runner(f, &dir, &sid)),
        "where its session reads it: {told}"
    );
    let first = dir.join(".pdo/prompts/w-iter-1.resume.md");
    std::fs::read_to_string(first).ok()
}

/// What an agent resumed on [`RUNNER_B`] after its Run was set aside reads
/// first: where it was, and no machine lost.
fn tells_the_move(first: Option<String>) {
    let first = first.expect("a first message");
    assert!(
        first.contains(&format!("Runner `{RUNNER_NAME}`")),
        "{first}"
    );
    assert!(first.contains("was set aside"), "{first}");
    assert!(!first.contains("was lost"), "{first}");
}

/// The Run of `w` (`isolated` or not), interrupted, moved to [`RUNNER_B`] by
/// the Drain of its Runner, as on 30 December 2026.
async fn moved_by_a_drain(isolated: bool) -> (Fixture, String) {
    let yaml = if isolated { ISOLATED_YAML } else { AGENT_YAML };
    let f = fixture(yaml, Some(RUNNER_B)).await;
    let run_id = create_run(&f.daemon).await;
    interrupted(&f, &run_id, isolated).await;
    let report = f
        .control
        .runners
        .drain(RUNNER, Duration::from_secs(1))
        .await;
    eprintln!("=== the Drain: {report:?}");
    assert_eq!(resumed_on(&f, &run_id).await, RUNNER_B);
    (f, run_id)
}

#[tokio::test]
async fn a_node_interrupted_before_a_drain_moved_its_run_resumes_its_conversation() {
    let (f, run_id) = moved_by_a_drain(false).await;
    tells_the_move(recover_resumes(&f, &run_id, false).await);
    wait_node(&f.daemon, &run_id, "w", "running").await;
}

#[tokio::test]
async fn an_isolated_node_interrupted_before_a_drain_resumes_in_its_sub_worktree_made_again() {
    let (f, run_id) = moved_by_a_drain(true).await;
    let dir = dir_on_runner(&f, &run_id, true).await;
    assert!(!dir.exists(), "not made on the new Runner yet");
    tells_the_move(recover_resumes(&f, &run_id, true).await);
    assert!(dir.join(".git").exists(), "its sub-worktree made again");
    wait_node(&f.daemon, &run_id, "w", "running").await;
}

/// Neither the new Runner nor the mirror has it: the reason names the mirror,
/// not a loss nor an agent that wrote nothing.
#[tokio::test]
async fn a_node_whose_run_moved_and_whose_conversation_nobody_holds_restarts_and_says_why() {
    let (f, run_id) = moved_by_a_drain(false).await;
    let sid = f.daemon.pinned_session_id(&run_id, "w").await;
    std::fs::remove_file(in_mirror(&f, &run_id, false, &sid)).unwrap();
    let (status, text) = recover(&f, &run_id).await;
    assert_eq!(status, 200, "{text}");
    let body: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(body["mechanism"], "restart_with_artifacts", "{body}");
    let reason = body["reason"].as_str().unwrap();
    assert!(
        reason.starts_with("conversation absent from the daemon"),
        "{reason}"
    );
    assert!(reason.contains("transcript mirror"), "{reason}");
    assert!(!reason.contains("lost"), "{reason}");
    assert!(!reason.contains("wrote"), "{reason}");
}

/// Its Runner lost its copy of the conversation, not the Run: it comes from
/// the mirror, and the node's files are not restored over.
#[tokio::test]
async fn a_node_whose_runner_no_longer_has_its_conversation_resumes_it_from_the_mirror_in_place() {
    let f = fixture(AGENT_YAML, None).await;
    let run_id = create_run(&f.daemon).await;
    let dir = interrupted(&f, &run_id, false).await;
    let sid = f.daemon.pinned_session_id(&run_id, "w").await;
    std::fs::remove_file(on_runner(&f, &dir, &sid)).unwrap();
    std::fs::write(dir.join("not-pushed.txt"), "since the last turn end").unwrap();
    std::fs::write(dir.join(".gitignore"), "edited\n").unwrap();

    let first = recover_resumes(&f, &run_id, false).await.unwrap();
    assert!(first.contains("in the same working directory"), "{first}");
    assert!(!first.contains("files tracked by git"), "{first}");
    assert!(dir.join("not-pushed.txt").is_file());
    let tracked = std::fs::read_to_string(dir.join(".gitignore")).unwrap();
    assert_eq!(tracked, "edited\n");
}

/// The same for an isolated node whose sub-worktree went too.
#[tokio::test]
async fn an_isolated_node_whose_sub_worktree_is_gone_resumes_in_a_new_one_and_is_told() {
    let f = fixture(ISOLATED_YAML, None).await;
    let run_id = create_run(&f.daemon).await;
    let dir = interrupted(&f, &run_id, true).await;
    let sid = f.daemon.pinned_session_id(&run_id, "w").await;
    std::fs::remove_file(on_runner(&f, &dir, &sid)).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();

    let first = recover_resumes(&f, &run_id, true).await.unwrap();
    assert!(first.contains("no longer existed on Runner"), "{first}");
    assert!(!first.contains("was lost"), "{first}");
    assert!(first.contains("carry on"), "{first}");
    assert!(dir.join(".git").exists(), "made again");
}

/// The same for one that waited for a person: it still does (CORE-563).
#[tokio::test]
async fn an_isolated_node_that_waited_still_waits_in_its_new_sub_worktree() {
    let f = fixture(ISOLATED_YAML, None).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let asked = json!({ "iter": 1, "message": "which colour?" });
    let path = format!("/runs/{run_id}/nodes/w/wait-user");
    post(&f.daemon, &path, asked).await;
    let dir = died_with_a_conversation(&f, &run_id, true).await;
    let sid = f.daemon.pinned_session_id(&run_id, "w").await;
    std::fs::remove_file(on_runner(&f, &dir, &sid)).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();

    let first = recover_resumes(&f, &run_id, true).await.unwrap();
    assert!(first.contains("no longer existed on Runner"), "{first}");
    assert!(first.contains("nobody answered yet"), "{first}");
    assert!(!first.contains("carry on"), "{first}");
    let run = run_state(&f.daemon, &run_id).await;
    assert_eq!(run["nodes"]["w"]["status"], "awaiting_user", "{run:#}");
    assert_eq!(run["awaiting_reason"], "which colour?", "{run:#}");
}

#[tokio::test]
async fn a_node_interrupted_before_a_person_set_its_run_aside_resumes_its_conversation() {
    let f = fixture(SIDE_BY_SIDE_YAML, None).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "x", "awaiting_user").await;
    converses(&f, &run_id, "x", false).await;
    interrupted(&f, &run_id, false).await;
    let body = post(&f.daemon, &format!("/runs/{run_id}/set-aside"), json!({})).await;
    eprintln!("=== set aside: {body}");
    let resp = reqwest::Client::new()
        .put(format!("{}/ext/test/runners/relaunch", f.daemon.url()))
        .json(&json!({ "resume_to": RUNNER_B }))
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success(), "{}", resp.status());
    let resume = json!({ "kind": "resume_run" });
    post(&f.daemon, &format!("/runs/{run_id}/commands"), resume).await;
    assert_eq!(resumed_on(&f, &run_id).await, RUNNER_B);
    tells_the_move(recover_resumes(&f, &run_id, false).await);
}

/// What a person gets who sets aside a Run whose only node is interrupted.
#[tokio::test]
async fn a_person_cannot_set_aside_a_run_whose_only_node_is_interrupted() {
    let f = fixture(AGENT_YAML, Some(RUNNER_B)).await;
    let run_id = create_run(&f.daemon).await;
    interrupted(&f, &run_id, false).await;
    let resp = reqwest::Client::new()
        .post(format!("{}/runs/{run_id}/set-aside", f.daemon.url()))
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    let (status, body) = (resp.status(), resp.text().await.unwrap());
    eprintln!("=== set aside answered {status}: {body}");
    assert_eq!(status, 409, "{body}");
}

/// Control: no Mise de côté, the same Runner.
#[tokio::test]
async fn control_a_node_recovered_where_it_ran_resumes_its_conversation() {
    let f = fixture(AGENT_YAML, None).await;
    let run_id = create_run(&f.daemon).await;
    interrupted(&f, &run_id, false).await;
    recover_resumes(&f, &run_id, false).await;
}

/// Control: the Drain gives the Run back to the Runner it left.
#[tokio::test]
async fn control_a_run_drained_and_back_on_its_runner_resumes_its_conversation() {
    let f = fixture(AGENT_YAML, None).await;
    let run_id = create_run(&f.daemon).await;
    interrupted(&f, &run_id, false).await;
    let report = f
        .control
        .runners
        .drain(RUNNER, Duration::from_secs(1))
        .await;
    eprintln!("=== the Drain: {report:?}");
    assert_eq!(resumed_on(&f, &run_id).await, RUNNER);
    recover_resumes(&f, &run_id, false).await;
}

/// The cause, by experiment: the only thing changed from the red test is the
/// conversation put by hand where the new Runner looks for it.
#[tokio::test]
async fn control_the_same_move_with_the_conversation_put_on_the_new_runner_by_hand_resumes_it() {
    let (f, run_id) = moved_by_a_drain(false).await;
    let sid = f.daemon.pinned_session_id(&run_id, "w").await;
    let there = on_runner(&f, &dir_on_runner(&f, &run_id, false).await, &sid);
    std::fs::create_dir_all(there.parent().unwrap()).unwrap();
    std::fs::copy(in_mirror(&f, &run_id, false, &sid), there).unwrap();
    recover_resumes(&f, &run_id, false).await;
}

/// The Run's events but `pipeline_modified`: the pipeline watcher appends it on
/// its own clock, when it notices late the files the Run's creation wrote.
async fn events_but_the_watchers(f: &Fixture, run_id: &str) -> Vec<Value> {
    let mut log = events(&f.daemon, run_id).await;
    log.retain(|e| e["kind"] != "pipeline_modified");
    log
}

/// Recover `w` while its Run is still set aside: refused, and nothing written.
async fn a_recover_while_set_aside_is_refused(waiting_for_a_runner: bool) {
    let f = fixture(SIDE_BY_SIDE_YAML, Some(RUNNER_B)).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "x", "awaiting_user").await;
    converses(&f, &run_id, "x", false).await;
    interrupted(&f, &run_id, false).await;
    let body = post(&f.daemon, &format!("/runs/{run_id}/set-aside"), json!({})).await;
    eprintln!("=== set aside: {body}");
    if waiting_for_a_runner {
        let runners = &f.control.runners;
        runners.answer(crate::test_extension::runners::Answer::Wait);
        let resume = json!({ "kind": "resume_run" });
        let body = post(&f.daemon, &format!("/runs/{run_id}/commands"), resume).await;
        eprintln!("=== resume asked: {body}");
    }
    let before = events_but_the_watchers(&f, &run_id).await;
    let (status, text) = recover(&f, &run_id).await;
    assert_eq!(status, 409, "{text}");
    let body: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(body["error"], "recover_refused", "{body}");
    assert_eq!(
        body["message"], "the Run is set aside: answer one of its nodes or resume it first",
        "{body}"
    );
    tokio::time::sleep(Duration::from_millis(500)).await;
    let after = events_but_the_watchers(&f, &run_id).await;
    let new = &after[before.len()..];
    assert!(new.is_empty(), "a refusal writes nothing: {new:#?}");
    let run = run_state(&f.daemon, &run_id).await;
    assert_eq!(run["nodes"]["w"]["status"], "interrupted", "{run:#}");
}

#[tokio::test]
async fn a_recover_while_its_run_is_set_aside_is_refused_and_writes_nothing() {
    a_recover_while_set_aside_is_refused(false).await;
}

#[tokio::test]
async fn a_recover_while_its_reprise_waits_for_a_runner_is_refused_and_writes_nothing() {
    a_recover_while_set_aside_is_refused(true).await;
}
