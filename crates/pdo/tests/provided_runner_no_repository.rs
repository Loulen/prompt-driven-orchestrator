//! A Run without a repository on a Runner an extension provides, against the
//! real daemon and a real `pdo runner`:
//!
//! - it is assigned like any other Run, its harnesses told; it works in a
//!   folder of the Runner, its input, its attachments, its artifacts and its
//!   live artifacts travel; its folder stays while it lives, and goes with
//!   its archive;
//! - it waits for a place with the reason, and is refused with the provider's;
//! - set aside then answered, it finds its folder on the Runner it left, an
//!   empty one on another, with its conversation, and its agent is told; the
//!   same once its Runner is lost;
//! - a Runner whose `pdo` is too old for it is not chosen, and the reason
//!   reads on the Run that waits, or in the refusal.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use crate::common::TestDaemon;
use crate::provided_runner::{
    agent_fixture_with, create_run, fixture, run_state, wait_for, wait_node, Fixture, PIPELINE,
};
use crate::provided_runner_resume_point::{post, project_dir, until, RUNNER_B};
use crate::provided_runner_set_aside::{is_set_aside, resumed};
use crate::test_extension::runners::{Answer, RunnerSetup, REFUSAL_CODE, RUNNER};
use pdo::extension_api::AssignmentRefusal;

/// `POST`/`PUT` `body` on `path`: its status and its answer.
async fn send(
    daemon: &TestDaemon,
    method: reqwest::Method,
    path: &str,
    body: Value,
) -> (u16, Value) {
    let resp = reqwest::Client::new()
        .request(method, format!("{}{path}", daemon.url()))
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = resp.status().as_u16();
    (status, resp.json().await.unwrap_or(Value::Null))
}

/// A Projet whose Dépôt membre holds the pipeline: its id.
pub(crate) async fn project(daemon: &TestDaemon) -> String {
    let (status, project) = send(
        daemon,
        reqwest::Method::POST,
        "/projects",
        json!({ "name": "Watch", "members": [daemon.target_repo()] }),
    )
    .await;
    assert_eq!(status, 201, "{project}");
    project["id"].as_str().unwrap().to_string()
}

/// `POST /runs` for a Run without a repository.
async fn post_run(daemon: &TestDaemon, project: &str) -> (u16, Value) {
    let body = json!({
        "pipeline": PIPELINE,
        "input": "hello",
        "no_repo": true,
        "project_id": project,
    });
    send(daemon, reqwest::Method::POST, "/runs", body).await
}

/// A Run without a repository, created in a new Projet: its id.
async fn create(f: &Fixture) -> String {
    create_in(f, &project(&f.daemon).await).await
}

/// A Run without a repository, created in `project`: its id.
pub(crate) async fn create_in(f: &Fixture, project: &str) -> String {
    let (status, body) = post_run(&f.daemon, project).await;
    assert_eq!(status, 201, "{body}");
    let preparation = &body["preparation"];
    assert!(
        preparation.is_null() || preparation["no_repo"] == true,
        "{body}"
    );
    body["run_id"].as_str().unwrap().to_string()
}

/// The same with an attachment `notes.txt` that holds `attached`.
async fn create_with_attachment(f: &Fixture) -> String {
    const BOUNDARY: &str = "pdonorepoboundary";
    let project = project(&f.daemon).await;
    let mut form = String::new();
    for (name, value) in [
        ("pipeline", PIPELINE),
        ("input", "hello"),
        ("no_repo", "true"),
        ("project_id", project.as_str()),
    ] {
        form.push_str(&format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
        ));
    }
    form.push_str(&format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"files\"; \
         filename=\"notes.txt\"\r\nContent-Type: text/plain\r\n\r\nattached\r\n--{BOUNDARY}--\r\n"
    ));
    let resp = reqwest::Client::new()
        .post(format!("{}/runs", f.daemon.url()))
        .header(
            "content-type",
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .body(form)
        .send()
        .await
        .unwrap();
    let status = resp.status().as_u16();
    let body: Value = resp.json().await.unwrap();
    assert_eq!(status, 201, "{body}");
    body["run_id"].as_str().unwrap().to_string()
}

/// The folder of the Run on the Runner that holds it.
async fn runner_folder(daemon: &TestDaemon, run_id: &str) -> PathBuf {
    let run = run_state(daemon, run_id).await;
    let run_dir = run["runner_workspace"]
        .as_str()
        .unwrap_or_else(|| panic!("the Run has a folder nowhere: {run:#}"));
    Path::new(run_dir).join("work")
}

/// The daemon's own folder of the Run, where its artifacts are mirrored.
pub(crate) fn mirror(daemon: &TestDaemon, run_id: &str) -> PathBuf {
    daemon.home().join(".pdo/runs").join(run_id)
}

/// The artifact `rel` of the Run, as its page reads it.
async fn artifact(daemon: &TestDaemon, run_id: &str, rel: &str) -> String {
    let url = format!("{}/runs/{run_id}/artifact?path={rel}", daemon.url());
    let resp = reqwest::get(url).await.unwrap();
    let status = resp.status();
    let text = resp.text().await.unwrap();
    assert_eq!(status, 200, "{rel}: {text}");
    text
}

async fn ends(daemon: &TestDaemon, run_id: &str) -> Value {
    let run = wait_for(
        daemon,
        run_id,
        "the Run to end",
        Duration::from_secs(90),
        |r| r["status"] == "completed" || r["status"] == "failed",
    )
    .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    run
}

/// The reason why the Run waits for a Runner, once it says one.
async fn waits_because(daemon: &TestDaemon, run_id: &str) -> String {
    let run = wait_for(
        daemon,
        run_id,
        "the Run to wait with a reason",
        Duration::from_secs(20),
        |r| r["status"] == "waiting_for_runner" && r["waiting"]["reason"].is_string(),
    )
    .await;
    run["waiting"]["reason"].as_str().unwrap().to_string()
}

async fn archive(daemon: &TestDaemon, run_id: &str) {
    let (status, body) = send(
        daemon,
        reqwest::Method::POST,
        &format!("/runs/{run_id}/commands"),
        json!({ "kind": "cleanup_run" }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["status"], "archived", "{body}");
    daemon.teardowns_settled().await;
}

/// `a` reads its input and its attachment, leaves a file in its folder and a
/// live artifact; `b` finds the file, and ends once the test says so (`GO`)
/// when the folder holds `HOLD`.
fn scripts() -> [String; 2] {
    let head = "#!/usr/bin/env bash\nset -euo pipefail\n";
    [
        format!(
            "{head}echo kept > kept.txt\n\
             live=.pdo/artifacts/a/iter-1/live; mkdir -p $live\n\
             echo 'half way' > $live/progress.md\n\
             [ -d .git ] || echo 'no repository here' >> $live/progress.md\n\
             notes=.pdo/artifacts/_input/notes.txt\n\
             printf '%s, %s, in %s\\n' \"$(cat .pdo/artifacts/_input/output.md)\" \
             \"$(cat $notes 2>/dev/null || echo nothing)\" \"$(pwd)\" > \"$PDO_OUTPUT_OUT\"\n"
        ),
        format!(
            "{head}if [ -f .pdo/artifacts/_input/notes.txt ]; then\n\
             while [ ! -f GO ]; do sleep 0.05; done; fi\n\
             cp kept.txt \"$PDO_OUTPUT_OUT\"\n"
        ),
    ]
}

#[tokio::test]
async fn it_runs_on_a_provided_runner_its_files_travel_and_its_folder_goes_with_its_archive() {
    let f = fixture(scripts(), |_| {}).await;
    let run_id = create_with_attachment(&f).await;
    wait_node(&f.daemon, &run_id, "b", "running").await;
    let asked = f.control.runners.requests();
    assert!(asked[0].without_repository, "{asked:?}");
    assert!(!asked[0].harnesses.is_empty(), "{asked:?}");

    let run = run_state(&f.daemon, &run_id).await;
    assert_eq!(run["runner"], RUNNER, "{run:#}");
    let folder = runner_folder(&f.daemon, &run_id).await;
    let on_the_runner = f.daemon.repo_root().join("runner-root");
    assert!(folder.starts_with(&on_the_runner), "{folder:?}");
    // What `a` read and wrote there reads on the daemon while the Run lives.
    let read = artifact(&f.daemon, &run_id, "a/iter-1/out/output.md").await;
    assert!(read.starts_with("hello"), "{read}");
    assert!(read.contains(", attached, in "), "{read}");
    assert!(read.trim_end().ends_with("/work"), "{read}");
    let progress = mirror(&f.daemon, &run_id).join("work/.pdo/artifacts/a/iter-1/live/progress.md");
    until("the live artifact", Duration::from_secs(20), || {
        std::fs::read_to_string(&progress).is_ok_and(|t| t == "half way\nno repository here\n")
    })
    .await;

    // Another Run ends and is archived there: the Runner tidies up, and
    // leaves the folder of the Run that lives.
    let other = create(&f).await;
    ends(&f.daemon, &other).await;
    let its_folder = runner_folder(&f.daemon, &other).await;
    assert!(its_folder.join("kept.txt").is_file());
    archive(&f.daemon, &other).await;
    until("the archived folder gone", Duration::from_secs(20), || {
        !its_folder.exists()
    })
    .await;
    assert!(folder.join("kept.txt").is_file(), "the live one stays");

    std::fs::write(folder.join("GO"), "").unwrap();
    ends(&f.daemon, &run_id).await;
    let read = artifact(&f.daemon, &run_id, "b/iter-1/out/output.md").await;
    assert_eq!(read, "kept\n", "`b` works in the folder of `a`");
    archive(&f.daemon, &run_id).await;
    let run_root = on_the_runner.join(RUNNER).join(&run_id);
    until("its folder gone", Duration::from_secs(20), || {
        !folder.exists() && !run_root.exists()
    })
    .await;
    // Nor on the daemon, which keeps its outputs.
    let here = mirror(&f.daemon, &run_id);
    assert!(!here.join("work").exists(), "its folder is gone");
    assert!(here.join("artifacts/b/iter-1/out/output.md").is_file());
}

#[tokio::test]
async fn it_waits_for_a_place_with_the_reason_then_starts() {
    let f = fixture(scripts(), |_| {}).await;
    f.control.runners.answer(Answer::Wait);
    let (status, _) = send(
        &f.daemon,
        reqwest::Method::PUT,
        "/ext/test/runners/wait-reason",
        json!({ "reason": "Every Runner is full." }),
    )
    .await;
    assert_eq!(status, 200);
    let run_id = create(&f).await;
    assert_eq!(
        waits_because(&f.daemon, &run_id).await,
        "Every Runner is full."
    );

    f.control.runners.answer(Answer::Runner);
    f.control.runners.place_freed();
    let run = ends(&f.daemon, &run_id).await;
    assert_eq!(run["runner"], RUNNER, "{run:#}");
    let last = f.control.runners.requests().pop().unwrap();
    assert!(last.waiting && last.without_repository, "{last:?}");
}

#[tokio::test]
async fn it_is_refused_with_the_reason_of_the_provider() {
    let f = fixture(scripts(), |_| {}).await;
    f.control
        .runners
        .answer(Answer::Refuse(AssignmentRefusal::new(
            REFUSAL_CODE,
            "Nobody here may run without a repository.",
        )));
    let (status, body) = post_run(&f.daemon, &project(&f.daemon).await).await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["code"], "run_refused", "{body}");
    assert_eq!(
        body["refusal"]["reason"], "Nobody here may run without a repository.",
        "{body}"
    );
    assert_eq!(f.daemon.get_json("/runs").await, json!([]), "no Run");
    let refused = f.control.runners.requests()[0].run_id.clone();
    assert!(!mirror(&f.daemon, &refused).exists(), "no folder left");
}

/// The agent session on a Runner. First: leaves a file in its folder and a
/// live artifact, then, once the test says so (`ASK`), declares a wait and
/// sits. Resumed: writes in its output what it finds of both.
const WORKS_THEN_ASKS: &str = "D=.pdo/artifacts/w/iter-1; \
     if [ -f untracked.txt ] || [ -f .pdo/prompts/w-iter-1.resume.md ]; then \
     mkdir -p $D/out; \
     printf 'folder: %s, live: %s\\n' \"$(cat untracked.txt 2>/dev/null || echo empty)\" \
     \"$(cat $D/live/notes.md)\" > $D/out/output.md; \
     pdo complete; sleep 600; \
     else mkdir -p $D/live; echo 'what matters' > $D/live/notes.md; \
     echo 'work in progress' > untracked.txt; \
     while [ ! -f ASK ]; do sleep 0.05; done; \
     pdo wait-user --message 'which colour?'; sleep 600; fi";

async fn agent(tweak: impl FnOnce(&mut RunnerSetup)) -> Fixture {
    agent_fixture_with(|setup| {
        setup.tmux_cmd = Some(WORKS_THEN_ASKS.to_string());
        setup.completion_wait_ms = 1_500;
        setup.relaunch_to = Some(RUNNER_B.to_string());
        tweak(setup);
    })
    .await
}

/// `w` waiting for a person on [`RUNNER`], its conversation (a code word)
/// and its live artifact in the daemon's mirror. Its folder there.
async fn waiting(f: &Fixture, run_id: &str) -> PathBuf {
    wait_node(&f.daemon, run_id, "w", "running").await;
    let folder = runner_folder(&f.daemon, run_id).await;
    let sid = f.daemon.pinned_session_id(run_id, "w").await;
    let project = project_dir(f, &folder);
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(
        project.join(format!("{sid}.jsonl")),
        "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"the code word is AUBERGINE\"}}\n",
    )
    .unwrap();
    let here = mirror(&f.daemon, run_id);
    let mirrored = pdo_run::application::paths::mirror_dir(&here, run_id)
        .join(pdo_harness::claude_transcript::encode_working_dir(
            &here.join("work"),
        ))
        .join(format!("{sid}.jsonl"));
    until(
        "the conversation in the mirror",
        Duration::from_secs(20),
        || std::fs::read_to_string(&mirrored).is_ok_and(|t| t.contains("AUBERGINE")),
    )
    .await;
    std::fs::write(folder.join("ASK"), "").unwrap();
    wait_node(&f.daemon, run_id, "w", "awaiting_user").await;
    let live = here.join("work/.pdo/artifacts/w/iter-1/live/notes.md");
    until(
        "the live artifact in the mirror",
        Duration::from_secs(20),
        || live.is_file(),
    )
    .await;
    folder
}

/// What the resumed session of `w` read first, in `folder`.
fn first_message(folder: &Path) -> String {
    std::fs::read_to_string(folder.join(".pdo/prompts/w-iter-1.resume.md")).unwrap()
}

/// `w`, resumed in `folder`, is told where it works and where its paths are.
fn told_its_folders(first: &str, folder: &Path) {
    let run_dir = folder.parent().unwrap();
    for told in [
        format!("Your working directory is `{}`", folder.display()),
        format!("now under `{}/`", run_dir.display()),
    ] {
        assert!(first.contains(&told), "{told} in {first}");
    }
}

/// The conversation of `w` where its harness reads it for `folder`.
async fn conversation(f: &Fixture, run_id: &str, folder: &Path) -> String {
    let sid = f.daemon.pinned_session_id(run_id, "w").await;
    std::fs::read_to_string(project_dir(f, folder).join(format!("{sid}.jsonl"))).unwrap()
}

/// `w` answered `blue`: the Run once back.
async fn answered(f: &Fixture, run_id: &str) -> Value {
    let path = format!("/runs/{run_id}/nodes/w/reply");
    post(&f.daemon, &path, json!({ "text": "blue, please" })).await;
    resumed(f, run_id).await
}

const OUTPUT: &str = "w/iter-1/out/output.md";

#[tokio::test]
async fn set_aside_then_answered_on_the_runner_it_left_it_finds_its_files() {
    let f = agent(|_| {}).await;
    let run_id = create(&f).await;
    let folder = waiting(&f, &run_id).await;
    // Told at its launch where what matters goes.
    let prompt = std::fs::read_to_string(folder.join(".pdo/prompts/w-iter-1.md")).unwrap();
    assert!(prompt.contains("## Working folder"), "{prompt}");
    is_set_aside(&f, &run_id).await;

    let run = answered(&f, &run_id).await;
    assert_eq!(run["runner"], RUNNER, "{run:#}");
    assert_eq!(runner_folder(&f.daemon, &run_id).await, folder);
    let first = first_message(&folder);
    assert!(first.contains("[pdo-answer]\nblue, please"), "{first}");
    assert!(!first.contains("empty"), "{first}");
    told_its_folders(&first, &folder);
    assert_eq!(run["last_resume"]["folder_empty"], Value::Null, "{run:#}");
    ends(&f.daemon, &run_id).await;
    assert_eq!(
        artifact(&f.daemon, &run_id, OUTPUT).await,
        "folder: work in progress, live: what matters\n"
    );
}

#[tokio::test]
async fn set_aside_then_answered_on_another_runner_its_folder_is_empty_and_its_agent_told() {
    let f = agent(|setup| setup.resume_to = Some(RUNNER_B.to_string())).await;
    let run_id = create(&f).await;
    let folder = waiting(&f, &run_id).await;
    is_set_aside(&f, &run_id).await;
    let aside = run_state(&f.daemon, &run_id).await;
    assert_eq!(aside["set_aside"]["no_repo"], true, "{aside:#}");

    let run = answered(&f, &run_id).await;
    assert_eq!(run["runner"], RUNNER_B, "{run:#}");
    assert_eq!(run["last_resume"]["folder_empty"], true, "{run:#}");
    let on_b = runner_folder(&f.daemon, &run_id).await;
    assert_ne!(on_b, folder);
    assert!(conversation(&f, &run_id, &on_b).await.contains("AUBERGINE"));
    let first = first_message(&on_b);
    assert!(first.contains("[pdo-answer]\nblue, please"), "{first}");
    assert!(first.contains("empty"), "{first}");
    assert!(first.contains("live artifacts"), "{first}");
    told_its_folders(&first, &on_b);
    ends(&f.daemon, &run_id).await;
    assert_eq!(
        artifact(&f.daemon, &run_id, OUTPUT).await,
        "folder: empty, live: what matters\n"
    );
}

#[tokio::test]
async fn its_runner_lost_it_resumes_on_another_one_in_an_empty_folder() {
    let f = agent(|_| {}).await;
    let run_id = create(&f).await;
    waiting(&f, &run_id).await;
    f.control.runners.kill(RUNNER);
    wait_node(&f.daemon, &run_id, "w", "interrupted").await;

    let path = format!("/runs/{run_id}/nodes/w/retry");
    let body = post(&f.daemon, &path, json!({})).await;
    assert_eq!(body["mechanism"], "reattach", "{body}");
    let run = ends(&f.daemon, &run_id).await;
    assert_eq!(run["runner"], RUNNER_B, "{run:#}");
    let on_b = runner_folder(&f.daemon, &run_id).await;
    assert!(conversation(&f, &run_id, &on_b).await.contains("AUBERGINE"));
    let first = first_message(&on_b);
    assert!(first.contains("empty"), "{first}");
    told_its_folders(&first, &on_b);
    assert_eq!(
        artifact(&f.daemon, &run_id, OUTPUT).await,
        "folder: empty, live: what matters\n"
    );
}

/// The Runner says revision 11, the last without this.
fn older(setup: &mut RunnerSetup) {
    setup.says_revision = Some(11);
}

const TOO_OLD: &str = "its pdo is too old for a Run without a repository \
                       (runner contract revision 11, 12 needed)";

#[tokio::test]
async fn a_runner_too_old_for_it_is_not_chosen_when_another_can_carry_it() {
    let f = fixture(scripts(), |setup| {
        older(setup);
        setup.fit = Some(RUNNER_B.to_string());
    })
    .await;
    let run = ends(&f.daemon, &create(&f).await).await;
    assert_eq!(run["runner"], RUNNER_B, "{run:#}");
    let last = f.control.runners.requests().pop().unwrap();
    assert_eq!(last.unfit.len(), 1, "{last:?}");
    assert_eq!(last.unfit[0].runner.as_str(), RUNNER);
    assert!(last.unfit[0].why.contains(TOO_OLD), "{last:?}");

    // It still carries the Runs that have a repository.
    let run = ends(&f.daemon, &create_run(&f.daemon).await).await;
    assert_eq!(run["runner"], RUNNER, "{run:#}");
}

#[tokio::test]
async fn it_waits_saying_so_when_every_runner_is_too_old_for_it() {
    let f = fixture(scripts(), older).await;
    let run_id = create(&f).await;
    let why = waits_because(&f.daemon, &run_id).await;
    assert!(why.contains(TOO_OLD), "{why}");
    // A Run that has a repository is not held behind it.
    let run = ends(&f.daemon, &create_run(&f.daemon).await).await;
    assert_eq!(run["runner"], RUNNER, "{run:#}");
    let run = run_state(&f.daemon, &run_id).await;
    assert_eq!(run["status"], "waiting_for_runner", "{run:#}");
}

#[tokio::test]
async fn a_provider_that_names_a_runner_too_old_leaves_it_to_the_embedded_one_or_has_it_refused() {
    let f = fixture(scripts(), |setup| {
        older(setup);
        setup.ignores_unfit = true;
    })
    .await;
    let run = ends(&f.daemon, &create(&f).await).await;
    assert!(run["runner"].is_null(), "on the embedded Runner: {run:#}");

    let (status, _) = send(
        &f.daemon,
        reqwest::Method::PUT,
        "/ext/test/runners/no-sandbox",
        json!({ "why": "no Runner here gives one" }),
    )
    .await;
    assert_eq!(status, 200);
    let (status, body) = post_run(&f.daemon, &project(&f.daemon).await).await;
    assert_eq!(status, 409, "{body}");
    let why = body["refusal"]["reason"].as_str().unwrap_or_default();
    assert!(why.contains(TOO_OLD), "{body}");
}
