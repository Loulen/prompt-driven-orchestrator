//! The Mise de côté of a Run on a Runner an extension provides (ADR-0133),
//! at the runner-contract seam, the test extension as the provider:
//!
//! - a Run whose node waits for a person is set aside (`POST
//!   /runs/{run_id}/set-aside`, or `Host::set_aside_run`): its node still
//!   waits, marked set aside, its place given back to the provider;
//! - each refusal says why: a node at work (with or without a delay), a
//!   conversation the daemon's mirror lacks, a Run on the embedded Runner;
//! - an answer resumes it on the Runner it left, or on another one, the
//!   answer delivered with the message that says it changed machine; a
//!   Resume does the same without an answer;
//! - with every Runner full, its Reprise waits ahead of the new Runs;
//! - a start of its Pipeline Manager resumes it first;
//! - a restart of the daemon reads it back set aside.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use crate::common::flow::git;
use crate::common::{ensure_pdo_on_path, TestDaemon};
use crate::provided_runner::{
    create_run, run_state, runner_worktree, seed, wait_for, wait_node, Fixture, AGENT_YAML,
};
use crate::provided_runner_resume_point::{
    asks_with_its_resume_point, completes, holds_a_conversation, on_two_runners, post, until,
    RUNNER_B,
};
use crate::test_extension::runners::{Answer, RunnerSetup, RUNNER, RUNNER_NAME};
use crate::test_extension::{Refusal, TestExtension};

async fn fixture_with(tweak: impl FnOnce(&mut RunnerSetup)) -> Fixture {
    crate::provided_runner::agent_fixture_with(|setup| {
        on_two_runners(setup);
        tweak(setup);
    })
    .await
}

/// `w` at work on [`RUNNER`], its conversation in the daemon's mirror, then
/// waiting for a person with its Point de reprise pushed. Its clone there.
async fn waiting(f: &Fixture, run_id: &str) -> PathBuf {
    wait_node(&f.daemon, run_id, "w", "running").await;
    let clone = runner_worktree(&f.daemon, run_id).await;
    holds_a_conversation(f, run_id, &clone).await;
    asks_with_its_resume_point(f, run_id, &clone).await;
    clone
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

/// The Run set aside, as its view says it.
pub(crate) async fn is_set_aside(f: &Fixture, run_id: &str) -> Value {
    let (status, body) = set_aside(&f.daemon, run_id, json!({})).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["nodes"], json!(["w"]), "{body}");
    assert_eq!(body["runner_name"], RUNNER_NAME, "{body}");
    let run = run_state(&f.daemon, run_id).await;
    assert_eq!(run["set_aside"]["phase"], "set_aside", "{run:#}");
    run
}

/// `w`'s answer to `text`: where the Reprise stands.
async fn reply(daemon: &TestDaemon, run_id: &str, text: &str) -> Value {
    post(
        daemon,
        &format!("/runs/{run_id}/nodes/w/reply"),
        json!({ "text": text }),
    )
    .await
}

/// What the resumed session of `w` read first, in its clone.
pub(crate) async fn first_message(f: &Fixture, run_id: &str) -> String {
    let clone = runner_worktree(&f.daemon, run_id).await;
    std::fs::read_to_string(clone.join(".pdo/prompts/w-iter-1.resume.md")).unwrap()
}

/// Until the Reprise of `run_id` is done.
pub(crate) async fn resumed(f: &Fixture, run_id: &str) -> Value {
    wait_for(
        &f.daemon,
        run_id,
        "the Reprise done",
        Duration::from_secs(60),
        |r| r["last_resume"].is_object() && r["set_aside"].is_null(),
    )
    .await
}

#[tokio::test]
async fn a_run_waiting_for_a_person_is_set_aside_and_gives_its_place_back() {
    let f = fixture_with(|_| {}).await;
    let run_id = create_run(&f.daemon).await;
    waiting(&f, &run_id).await;

    let run = is_set_aside(&f, &run_id).await;
    // Its node still waits for a person, marked; the Run too.
    assert_eq!(run["status"], "awaiting_user", "{run:#}");
    assert_eq!(run["nodes"]["w"]["status"], "awaiting_user", "{run:#}");
    assert_eq!(run["nodes"]["w"]["set_aside"], true, "{run:#}");
    assert_eq!(run["set_aside"]["runner_name"], RUNNER_NAME, "{run:#}");
    // On no Runner any more, its provider told.
    assert!(run["runner"].is_null(), "{run:#}");
    assert!(f.control.runners.forgotten().contains(&run_id));
    let list = f.daemon.get_json("/runs").await;
    let row = list
        .as_array()
        .or_else(|| list["runs"].as_array())
        .and_then(|runs| runs.iter().find(|r| r["run_id"] == run_id.as_str()))
        .cloned()
        .unwrap_or(Value::Null);
    assert_eq!(row["set_aside"]["phase"], "set_aside", "{row:#}");
    // Its conversation still reads, from the daemon's mirror.
    let path = format!("/runs/{run_id}/nodes/w/transcript?iter=1&after=0&limit=200");
    let page = f.daemon.get_json(&path).await;
    let entries = page["entries"].to_string();
    assert!(entries.contains("the code word is AUBERGINE"), "{page:#}");
    // Still the same a few seconds later: its stopped session is no dead one.
    tokio::time::sleep(Duration::from_secs(3)).await;
    let run = run_state(&f.daemon, &run_id).await;
    assert_eq!(run["nodes"]["w"]["status"], "awaiting_user", "{run:#}");
    // Twice: refused.
    let (status, body) = set_aside(&f.daemon, &run_id, json!({})).await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["error"], "already_set_aside", "{body}");
}

#[tokio::test]
async fn each_refusal_says_why_and_leaves_the_run_on_its_runner() {
    let f = fixture_with(|_| {}).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let clone = runner_worktree(&f.daemon, &run_id).await;

    // At work, no delay.
    let (status, body) = set_aside(&f.daemon, &run_id, json!({})).await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["error"], "node_working", "{body}");
    assert_eq!(body["node_id"], "w", "{body}");
    // At work past its delay.
    let (status, body) = set_aside(&f.daemon, &run_id, json!({ "turn_delay_secs": 1 })).await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["error"], "turn_not_ended", "{body}");
    // Waiting, but its conversation is not in the daemon's mirror: through
    // the extension's Host this time.
    asks_with_its_resume_point(&f, &run_id, &clone).await;
    let refusal = f
        .control
        .runners
        .set_aside(&run_id, None)
        .await
        .unwrap_err();
    assert_eq!(refusal.code, "conversation_missing", "{refusal}");
    assert_eq!(refusal.node_id.as_deref(), Some("w"));

    let run = run_state(&f.daemon, &run_id).await;
    assert!(run["set_aside"].is_null(), "{run:#}");
    assert_eq!(run["runner"], RUNNER, "{run:#}");
    assert!(f.control.runners.forgotten().is_empty());

    // No such Run.
    let (status, body) = set_aside(&f.daemon, "no-such-run", json!({})).await;
    assert_eq!(status, 404, "{body}");
    assert_eq!(body["error"], "run_not_found", "{body}");

    // A Run on the embedded Runner takes no place to give back.
    f.control.runners.answer(Answer::Embedded);
    let embedded = create_run(&f.daemon).await;
    let (status, body) = set_aside(&f.daemon, &embedded, json!({})).await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["error"], "embedded_runner", "{body}");
}

#[tokio::test]
async fn a_node_at_work_is_waited_for_within_the_delay() {
    let f = fixture_with(|_| {}).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    holds_a_conversation(&f, &run_id, &clone).await;

    let (daemon_url, run) = (f.daemon.url(), run_id.clone());
    let asked = tokio::spawn(async move {
        reqwest::Client::new()
            .post(format!("{daemon_url}/runs/{run}/set-aside"))
            .json(&json!({ "turn_delay_secs": 30 }))
            .send()
            .await
            .unwrap()
            .status()
            .as_u16()
    });
    tokio::time::sleep(Duration::from_secs(1)).await;
    asks_with_its_resume_point(&f, &run_id, &clone).await;
    assert_eq!(asked.await.unwrap(), 200);
    let run = run_state(&f.daemon, &run_id).await;
    assert_eq!(run["nodes"]["w"]["set_aside"], true, "{run:#}");
}

#[tokio::test]
async fn an_answer_resumes_it_on_the_runner_it_left_and_is_delivered() {
    let f = fixture_with(|_| {}).await;
    let run_id = create_run(&f.daemon).await;
    waiting(&f, &run_id).await;
    let sid = f.daemon.pinned_session_id(&run_id, "w").await;
    is_set_aside(&f, &run_id).await;

    let body = reply(&f.daemon, &run_id, "blue, please").await;
    assert_eq!(body["resumed"], true, "{body}");
    assert_eq!(body["set_aside"]["phase"], "resuming", "{body}");
    assert_eq!(body["set_aside"]["runner_name"], RUNNER_NAME, "{body}");
    // Asked naming the Runner it left.
    let last = f.control.runners.requests().pop().unwrap();
    assert_eq!(
        last.previous_runner.as_ref().map(|r| r.as_str()),
        Some(RUNNER)
    );

    let run = resumed(&f, &run_id).await;
    assert_eq!(run["runner"], RUNNER, "{run:#}");
    assert_eq!(run["last_resume"]["runner_name"], RUNNER_NAME, "{run:#}");
    assert_eq!(run["last_resume"]["nodes"], json!(["w"]), "{run:#}");
    // The same session, resumed by its identity, told and answered.
    assert_eq!(f.daemon.pinned_session_id(&run_id, "w").await, sid);
    let first = first_message(&f, &run_id).await;
    assert!(first.contains("set this Run aside"), "{first}");
    assert!(first.contains("[pdo-answer]\nblue, please"), "{first}");
    assert_eq!(
        completes(&f, &run_id).await,
        "resumed with work in progress\n"
    );
}

#[tokio::test]
async fn a_resume_without_an_answer_brings_it_back_on_another_runner() {
    let f = fixture_with(|setup| setup.resume_to = Some(RUNNER_B.to_string())).await;
    let run_id = create_run(&f.daemon).await;
    let clone = waiting(&f, &run_id).await;
    // Through the extension's Host.
    f.control.runners.set_aside(&run_id, None).await.unwrap();
    assert_eq!(
        run_state(&f.daemon, &run_id).await["nodes"]["w"]["set_aside"],
        true
    );

    let body = post(
        &f.daemon,
        &format!("/runs/{run_id}/commands"),
        json!({ "kind": "resume_run" }),
    )
    .await;
    assert_eq!(body["set_aside"]["phase"], "resuming", "{body}");
    assert_eq!(body["set_aside"]["runner_name"], RUNNER_B, "{body}");

    let run = resumed(&f, &run_id).await;
    assert_eq!(run["runner"], RUNNER_B, "{run:#}");
    assert_eq!(run["last_resume"]["from_name"], RUNNER_NAME, "{run:#}");
    let on_b = runner_worktree(&f.daemon, &run_id).await;
    assert_ne!(on_b, clone);
    let first = first_message(&f, &run_id).await;
    assert!(first.contains(&format!("Runner `{RUNNER_B}`")), "{first}");
    assert!(first.contains("Nobody answered yet"), "{first}");
    assert!(!first.contains("[pdo-answer]"), "{first}");
    // Back, it still waits for an answer: its wait recorded again, whole.
    let events: Vec<Value> = crate::provided_runner::events(&f.daemon, &run_id)
        .await
        .into_iter()
        .filter(|e| e["node_id"] == "w")
        .collect();
    let back = events.iter().rposition(|e| e["kind"] == "node_started");
    let wait = events[back.unwrap()..]
        .iter()
        .find(|e| e["kind"] == "node_awaiting_user")
        .unwrap_or_else(|| panic!("no wait recorded again: {events:#?}"));
    assert_eq!(
        wait["payload"],
        json!({
            "cause": "declared",
            "message": "which colour?",
            "options": ["blue", "green"],
            "multi": true,
        })
    );
    assert_eq!(
        completes(&f, &run_id).await,
        "resumed with work in progress\n"
    );
}

/// CORE-690: the node stopped while its resumed session launches stays
/// stopped: it does not wait again for an answer, with no session to give it to.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_node_stopped_while_its_reprise_launches_stays_stopped() {
    let f = fixture_with(|_| {}).await;
    let run_id = create_run(&f.daemon).await;
    waiting(&f, &run_id).await;
    is_set_aside(&f, &run_id).await;
    let of_w = |events: Vec<Value>| -> Vec<String> {
        events
            .into_iter()
            .filter(|e| e["node_id"] == "w")
            .map(|e| e["kind"].as_str().unwrap_or_default().to_string())
            .collect()
    };
    let starts = |kinds: &[String]| kinds.iter().filter(|k| *k == "node_started").count();
    let logged = || async { of_w(crate::provided_runner::events(&f.daemon, &run_id).await) };
    let before = starts(&logged().await);

    // Its session is held on the Runner until the Stop is recorded.
    f.control.runners.launch_as(120_000);
    let url = f.daemon.url();
    let post_later = |path: String, body: Value| {
        let url = format!("{url}{path}");
        tokio::spawn(async move { reqwest::Client::new().post(url).json(&body).send().await })
    };
    let resume = post_later(
        format!("/runs/{run_id}/commands"),
        json!({ "kind": "resume_run" }),
    );
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    while starts(&logged().await) == before {
        assert!(std::time::Instant::now() < deadline, "never resumed");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let stop = post_later(format!("/runs/{run_id}/nodes/w/stop"), json!({}));
    wait_node(&f.daemon, &run_id, "w", "stopped").await;
    f.control.runners.launch_as(0);
    assert!(stop.await.unwrap().unwrap().status().is_success());
    assert!(resume.await.unwrap().unwrap().status().is_success());

    let run = resumed(&f, &run_id).await;
    assert_eq!(run["nodes"]["w"]["status"], "stopped", "{run:#}");
    let kinds = logged().await;
    assert_eq!(kinds.last().unwrap(), "node_stopped", "{kinds:?}");
}

#[tokio::test]
async fn a_text_an_extension_writes_to_its_node_resumes_it_and_is_delivered() {
    let f = fixture_with(|_| {}).await;
    let run_id = create_run(&f.daemon).await;
    waiting(&f, &run_id).await;
    is_set_aside(&f, &run_id).await;

    // The Inbox of an extension: `Host::write_to_node`.
    let body = post(
        &f.daemon,
        &format!("/ext/test/runs/{run_id}/nodes/w/write"),
        json!({ "text": "yellow" }),
    )
    .await;
    assert_eq!(body["written"]["node_id"], "w", "{body}");
    resumed(&f, &run_id).await;
    let first = first_message(&f, &run_id).await;
    assert!(first.contains("[pdo-answer]\nyellow"), "{first}");
    assert_eq!(
        completes(&f, &run_id).await,
        "resumed with work in progress\n"
    );
}

#[tokio::test]
async fn with_every_runner_full_its_reprise_waits_ahead_of_the_new_runs_its_answer_kept() {
    let f = fixture_with(|_| {}).await;
    let run_id = create_run(&f.daemon).await;
    waiting(&f, &run_id).await;
    is_set_aside(&f, &run_id).await;

    f.control.runners.answer(Answer::Wait);
    let body = reply(&f.daemon, &run_id, "green").await;
    assert_eq!(body["set_aside"]["phase"], "waiting", "{body}");
    let run = run_state(&f.daemon, &run_id).await;
    assert_eq!(run["set_aside"]["phase"], "waiting", "{run:#}");
    assert_eq!(run["set_aside"]["queue_rank"], 1, "{run:#}");
    assert_eq!(run["set_aside"]["answers"][0]["text"], "green", "{run:#}");
    let newer = create_run(&f.daemon).await;
    assert_eq!(
        run_state(&f.daemon, &newer).await["status"],
        "waiting_for_runner"
    );

    let before = f.control.runners.requests().len();
    f.control.runners.answer(Answer::Runner);
    f.control.runners.place_freed();
    resumed(&f, &run_id).await;
    // Its Reprise was asked before the newer Run.
    let asked: Vec<String> = f.control.runners.requests()[before..]
        .iter()
        .map(|r| r.run_id.clone())
        .collect();
    assert_eq!(asked.first(), Some(&run_id), "{asked:?}");
    let first = first_message(&f, &run_id).await;
    assert!(first.contains("[pdo-answer]\ngreen"), "{first}");
    assert_eq!(
        completes(&f, &run_id).await,
        "resumed with work in progress\n"
    );
}

#[tokio::test]
async fn a_start_of_its_pipeline_manager_resumes_it_first() {
    let f = fixture_with(|_| {}).await;
    let run_id = create_run(&f.daemon).await;
    waiting(&f, &run_id).await;
    is_set_aside(&f, &run_id).await;

    let resp = reqwest::Client::new()
        .post(format!("{}/runs/{run_id}/manager/start", f.daemon.url()))
        .send()
        .await
        .unwrap();
    let status = resp.status();
    assert!(status.is_success(), "{status}");
    let run = run_state(&f.daemon, &run_id).await;
    assert!(run["set_aside"].is_null(), "resumed before: {run:#}");
    assert_eq!(run["runner"], RUNNER, "{run:#}");
    assert_eq!(
        completes(&f, &run_id).await,
        "resumed with work in progress\n"
    );
}

/// A daemon over `root`, its Runners as [`on_two_runners`] says.
pub(crate) async fn daemon_at(root: &Path) -> Fixture {
    ensure_pdo_on_path();
    let (extension, control) = TestExtension::new(Refusal::Nothing);
    let mut setup = RunnerSetup::under(root);
    on_two_runners(&mut setup);
    control.runners.enable(setup);
    let daemon = TestDaemon::spawn_at_with_extensions(root, extension.boxed())
        .await
        .unwrap();
    Fixture { daemon, control }
}

/// `w` at work on [`RUNNER`] in the repository `root`, its conversation in
/// the daemon's mirror, then waiting with its Point de reprise pushed.
pub(crate) async fn waiting_in(root: &Path, f: &Fixture, run_id: &str) {
    wait_node(&f.daemon, run_id, "w", "running").await;
    let clone = runner_worktree(&f.daemon, run_id).await;
    let sid = f.daemon.pinned_session_id(run_id, "w").await;
    let project = root
        .join("runner-home/.claude/projects")
        .join(pdo_harness::claude_transcript::encode_working_dir(&clone));
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(
        project.join(format!("{sid}.jsonl")),
        "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"AUBERGINE\"}}\n",
    )
    .unwrap();
    let mirrored = root
        .join(".pdo/runs")
        .join(run_id)
        .join("transcripts")
        .join(pdo_harness::claude_transcript::encode_working_dir(
            &root.join(".pdo/runs").join(run_id).join("worktree"),
        ))
        .join(format!("{sid}.jsonl"));
    until(
        "the conversation in the mirror",
        Duration::from_secs(20),
        || mirrored.is_file(),
    )
    .await;
    std::fs::write(clone.join("ASK"), "").unwrap();
    wait_node(&f.daemon, run_id, "w", "awaiting_user").await;
    let remote = root.join("remote.git");
    until("the Point de reprise", Duration::from_secs(20), || {
        !git(
            root,
            &[
                "ls-remote",
                &remote.to_string_lossy(),
                &format!("refs/pdo/runs/{run_id}/w/*"),
            ],
        )
        .trim()
        .is_empty()
    })
    .await;
}

#[tokio::test]
async fn a_restart_reads_it_back_set_aside_and_an_answer_still_resumes_it() {
    let root = tempfile::tempdir().unwrap();
    seed(AGENT_YAML, vec![("w", "do it".to_string())])(root.path()).unwrap();
    let f = daemon_at(root.path()).await;
    let resp = reqwest::Client::new()
        .post(format!("{}/runs", f.daemon.url()))
        .json(&json!({
            "pipeline": crate::provided_runner::PIPELINE,
            "input": "hello",
            "target_repo": root.path(),
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 201);
    let run_id = resp.json::<Value>().await.unwrap()["run_id"]
        .as_str()
        .unwrap()
        .to_string();
    waiting_in(root.path(), &f, &run_id).await;
    is_set_aside(&f, &run_id).await;
    drop(f);

    let f = daemon_at(root.path()).await;
    // Read back set aside: neither interrupted nor on a Runner.
    f.daemon.run_boot_recovery_tick().await;
    f.daemon.run_stale_detection_tick().await;
    let run = run_state(&f.daemon, &run_id).await;
    assert_eq!(run["nodes"]["w"]["status"], "awaiting_user", "{run:#}");
    assert_eq!(run["nodes"]["w"]["set_aside"], true, "{run:#}");
    assert_eq!(run["set_aside"]["phase"], "set_aside", "{run:#}");
    assert!(run["runner"].is_null(), "{run:#}");
    assert!(f.control.runners.requests().is_empty(), "nothing asked");

    let body = reply(&f.daemon, &run_id, "red").await;
    assert_eq!(body["set_aside"]["phase"], "resuming", "{body}");
    resumed(&f, &run_id).await;
    assert!(first_message(&f, &run_id)
        .await
        .contains("[pdo-answer]\nred"));
    let run = wait_for(
        &f.daemon,
        &run_id,
        "the Run to end",
        Duration::from_secs(60),
        |r| r["status"] == "completed" || r["status"] == "failed",
    )
    .await;
    assert_eq!(run["status"], "completed", "{run:#}");
}
