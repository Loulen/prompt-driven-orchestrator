//! An Affectation that waits for a place or refuses the Run (API 0.46), the
//! test extension as the provider:
//!
//! - a provider whose Runners are full has the Run wait: created, nothing
//!   started, its place in the queue on the Run and in the list; after the
//!   signal of a free place, the waiting Runs leave in order of creation and
//!   run on the Runner the new Affectation names;
//! - a restart of the daemon keeps a waiting Run waiting, and asks again;
//! - stopping a waiting Run ends it without starting anything;
//! - why it waits is read on the Run by whoever reads it, until it leaves;
//! - a provider that gives no Sandbox has the core refuse the Runs that ask
//!   for one, naming whose choice it is (the Run, its Trigger, the instance);
//! - while the embedded Runner takes no Run, one that no provided Runner can
//!   host is refused instead of falling back there;
//! - a refused Run is not created: `409` with the reason and the remedy, the
//!   CLI exits `5`, the Trigger's fire is `refused`, no branch is pushed.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use serde_json::{json, Value};

use crate::common::{ensure_pdo_on_path, TestDaemon};
use crate::provided_runner::{
    events, remote_branch, run_state, script, seed, wait_for, Fixture, PIPELINE, YAML,
};
use crate::test_extension::runners::{Answer, RunnerSetup, REFUSAL_CODE, RUNNER};
use crate::test_extension::{Refusal, TestExtension};
use pdo::extension_api::{AssignmentRefusal, WaitReason};

/// A daemon over `root` with the test extension answering `answer`; its
/// Runner enabled when `runner` says so.
async fn daemon_at(root: &Path, answer: Answer, runner: bool) -> Fixture {
    ensure_pdo_on_path();
    let (extension, control) = TestExtension::new(Refusal::Nothing);
    control.runners.answer(answer);
    if runner {
        control.runners.enable(RunnerSetup::under(root));
    }
    let daemon = TestDaemon::spawn_at_with_extensions(root, extension.boxed())
        .await
        .unwrap();
    Fixture { daemon, control }
}

/// A seeded repository (two scripts, a bare `origin`) in a fresh folder.
fn seeded() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    seed(YAML, vec![("a", script("a")), ("b", script("b"))])(root.path()).unwrap();
    root
}

/// `POST /runs` on the repository `root` the daemon serves.
async fn post_run(daemon: &TestDaemon, root: &Path) -> (u16, Value) {
    post_run_in(daemon, root, None).await
}

/// [`post_run`], its Sandbox chosen explicitly when `sandbox` says so.
async fn post_run_in(daemon: &TestDaemon, root: &Path, sandbox: Option<&str>) -> (u16, Value) {
    let mut body = json!({
        "pipeline": PIPELINE,
        "input": "hello",
        "target_repo": root,
    });
    if let Some(profile) = sandbox {
        body["sandbox"] = json!(profile);
    }
    let resp = reqwest::Client::new()
        .post(format!("{}/runs", daemon.url()))
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = resp.status().as_u16();
    (status, resp.json().await.unwrap_or(Value::Null))
}

/// `PUT /ext/test/runners/wait-reason`: what the test provider says of why
/// a waiting Run waits.
async fn say_why_it_waits(daemon: &TestDaemon, said: Value) {
    let resp = reqwest::Client::new()
        .put(format!("{}/ext/test/runners/wait-reason", daemon.url()))
        .json(&said)
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success(), "{}", resp.status());
}

async fn waiting_run(daemon: &TestDaemon, root: &Path) -> String {
    let (status, body) = post_run(daemon, root).await;
    assert_eq!(status, 201, "a waiting Run is created: {body}");
    // Its creation says it waits, and where in line.
    assert!(body["queue_rank"].as_u64().is_some(), "{body}");
    body["run_id"].as_str().unwrap().to_string()
}

/// Whether `node` of `run` never started: absent, or pending.
fn never_started(run: &Value, node: &str) -> bool {
    let status = &run["nodes"][node]["status"];
    status.is_null() || *status == "pending"
}

/// Nothing of the Run started: its status, its nodes, its Manager.
fn assert_nothing_started(run: &Value) {
    assert_eq!(run["status"], "waiting_for_runner", "{run:#}");
    for node in ["a", "b"] {
        assert!(never_started(run, node), "{run:#}");
    }
    assert_eq!(run["has_manager"], false, "{run:#}");
}

async fn until_done(daemon: &TestDaemon, run_id: &str) -> Value {
    wait_for(
        daemon,
        run_id,
        "the Run to end",
        Duration::from_secs(90),
        |r| r["status"] == "completed" || r["status"] == "failed",
    )
    .await
}

#[tokio::test]
async fn a_created_run_that_waits_says_why_when_its_provider_does() {
    let root = seeded();
    let f = daemon_at(root.path(), Answer::Wait, false).await;
    // A provider with nothing more to say than « full »: no `waiting`.
    let (status, body) = post_run(&f.daemon, root.path()).await;
    assert_eq!(status, 201, "{body}");
    assert!(body.get("waiting").is_none(), "{body}");
    let first = body["run_id"].as_str().unwrap().to_string();
    assert!(
        f.control
            .runners
            .wait_readers()
            .iter()
            .any(|(run, _)| *run == first),
        "the provider is asked why the created Run waits"
    );

    // Said through the route a demo daemon offers.
    say_why_it_waits(
        &f.daemon,
        json!({
            "reason": "Only one Runner carries it",
            "remedy": "Save a token in your Profile",
            "link": "#/profile"
        }),
    )
    .await;
    let (status, body) = post_run(&f.daemon, root.path()).await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(body["queue_rank"], 2, "{body}");
    assert_eq!(
        body["waiting"]["reason"], "Only one Runner carries it",
        "{body}"
    );
    assert_eq!(body["waiting"]["remedy"], "Save a token in your Profile");
    // A link of the interface, under the Public URL.
    let link = body["waiting"]["link"].as_str().unwrap_or_default();
    assert!(
        link.starts_with("http") && link.ends_with("/#/profile") && !link.contains("//#"),
        "{body}"
    );

    // A provider that panics saying why: the Run is created, waits, says nothing more.
    say_why_it_waits(&f.daemon, json!({"panic": true})).await;
    let (status, body) = post_run(&f.daemon, root.path()).await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(body["queue_rank"], 3, "{body}");
    assert!(body.get("waiting").is_none(), "{body}");

    // Said in Rust, then taken back: nothing more said.
    f.control
        .runners
        .say_why_it_waits(Some(WaitReason::new("Only one Runner carries it")));
    say_why_it_waits(&f.daemon, Value::Null).await;
    let (status, body) = post_run(&f.daemon, root.path()).await;
    assert_eq!(status, 201, "{body}");
    assert!(body.get("waiting").is_none(), "{body}");

    // A Run that does not wait is never asked about.
    f.control.runners.answer(Answer::Embedded);
    let asked = f.control.runners.wait_readers().len();
    let (status, body) = post_run(&f.daemon, root.path()).await;
    assert_eq!(status, 201, "{body}");
    assert!(body.get("waiting").is_none(), "{body}");
    assert_eq!(f.control.runners.wait_readers().len(), asked);
}

#[tokio::test]
async fn a_blank_text_of_the_provider_counts_as_nothing_said() {
    let root = seeded();
    let f = daemon_at(root.path(), Answer::Wait, false).await;
    // A blank reason: the Run waits, says nothing more.
    say_why_it_waits(
        &f.daemon,
        json!({"reason": "   ", "remedy": "Add a Runner"}),
    )
    .await;
    let (status, body) = post_run(&f.daemon, root.path()).await;
    assert_eq!(status, 201, "{body}");
    assert!(body["queue_rank"].as_u64().is_some(), "{body}");
    assert!(body.get("waiting").is_none(), "{body}");

    // A blank remedy and link: the reason alone.
    say_why_it_waits(
        &f.daemon,
        json!({"reason": "Full", "remedy": "  ", "link": ""}),
    )
    .await;
    let (status, body) = post_run(&f.daemon, root.path()).await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(body["waiting"], json!({"reason": "Full"}), "{body}");
}

#[tokio::test]
async fn full_runners_have_the_runs_wait_then_leave_in_order_on_the_signal() {
    let root = seeded();
    let f = daemon_at(root.path(), Answer::Wait, true).await;
    let first = waiting_run(&f.daemon, root.path()).await;
    let second = waiting_run(&f.daemon, root.path()).await;

    let run = run_state(&f.daemon, &first).await;
    assert_nothing_started(&run);
    assert_eq!(run["queue_rank"], 1, "{run:#}");
    assert_eq!(run_state(&f.daemon, &second).await["queue_rank"], 2);
    let list = f.daemon.get_json("/runs").await;
    let rank_of = |id: &str| {
        list.as_array()
            .unwrap()
            .iter()
            .find(|r| r["run_id"] == id)
            .map(|r| r["queue_rank"].clone())
    };
    assert_eq!(rank_of(&first), Some(json!(1)), "{list:#}");
    assert_eq!(rank_of(&second), Some(json!(2)), "{list:#}");
    // Nothing pushed for a Run no Runner took.
    assert_eq!(remote_branch(root.path(), &first), None);
    // A Manager does not start on a waiting Run either.
    let resp = reqwest::Client::new()
        .post(format!("{}/runs/{first}/manager/start", f.daemon.url()))
        .send()
        .await
        .unwrap();
    assert!(
        !resp.status().is_success(),
        "no Manager before a Runner: {}",
        resp.status()
    );

    // A signal while still full: they keep waiting.
    f.control.runners.place_freed();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_nothing_started(&run_state(&f.daemon, &first).await);

    f.control.runners.answer(Answer::Runner);
    f.control.runners.place_freed();
    for run_id in [&first, &second] {
        let run = until_done(&f.daemon, run_id).await;
        assert_eq!(run["status"], "completed", "{run:#}");
        assert_eq!(run["runner"], RUNNER, "on the Runner it was given: {run:#}");
        assert!(remote_branch(root.path(), run_id).is_some());
    }
    // Asked again in order of creation, as waiting Runs.
    let asked: Vec<String> = f
        .control
        .runners
        .requests()
        .into_iter()
        .filter(|r| r.waiting)
        .map(|r| r.run_id)
        .collect();
    let first_ask = asked.iter().position(|id| *id == first).unwrap();
    let second_ask = asked.iter().position(|id| *id == second).unwrap();
    assert!(first_ask < second_ask, "FIFO: {asked:?}");
    // Left the queue once, for its Runner.
    let left: Vec<Value> = events(&f.daemon, &first)
        .await
        .into_iter()
        .filter(|e| e["kind"] == "run_waiting_for_runner" || e["kind"] == "run_assigned")
        .map(|e| e["kind"].clone())
        .collect();
    assert_eq!(
        left,
        vec![json!("run_waiting_for_runner"), json!("run_assigned")]
    );
}

#[tokio::test]
async fn a_waiting_run_still_waits_after_a_restart_and_leaves_on_the_embedded_runner() {
    let root = seeded();
    let f = daemon_at(root.path(), Answer::Wait, false).await;
    let run_id = waiting_run(&f.daemon, root.path()).await;
    drop(f);

    let f = daemon_at(root.path(), Answer::Wait, false).await;
    // The restart asked again, and the Run still waits.
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !f
        .control
        .runners
        .requests()
        .iter()
        .any(|r| r.run_id == run_id && r.waiting)
    {
        assert!(std::time::Instant::now() < deadline, "never asked again");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_nothing_started(&run_state(&f.daemon, &run_id).await);

    // The provider has a place: the embedded Runner, here.
    f.control.runners.answer(Answer::Runner);
    f.control.runners.place_freed();
    let run = until_done(&f.daemon, &run_id).await;
    assert_eq!(run["status"], "completed", "{run:#}");
    assert!(run["runner"].is_null(), "{run:#}");
}

#[tokio::test]
async fn stopping_a_waiting_run_ends_it_without_starting_anything() {
    let root = seeded();
    let f = daemon_at(root.path(), Answer::Wait, false).await;
    let stopped = waiting_run(&f.daemon, root.path()).await;
    let next = waiting_run(&f.daemon, root.path()).await;
    let resp = reqwest::Client::new()
        .post(format!("{}/runs/{stopped}/commands", f.daemon.url()))
        .json(&json!({ "kind": "cancel_run" }))
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success(), "{}", resp.status());
    let run = run_state(&f.daemon, &stopped).await;
    assert_eq!(run["status"], "halted", "{run:#}");
    assert!(never_started(&run, "a"), "{run:#}");
    // Its view says so: the UI greys its Reopen with why.
    assert_eq!(run["never_had_a_runner"], true, "{run:#}");
    // The one behind it moves up.
    assert_eq!(run_state(&f.daemon, &next).await["queue_rank"], 1);
    // Never had a Runner: it cannot be driven again in place.
    for kind in ["reopen_run", "resume_run"] {
        let resp = reqwest::Client::new()
            .post(format!("{}/runs/{stopped}/commands", f.daemon.url()))
            .json(&json!({ "kind": kind }))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 409, "{kind}");
    }

    f.control.runners.answer(Answer::Runner);
    f.control.runners.place_freed();
    until_done(&f.daemon, &next).await;
    let run = run_state(&f.daemon, &stopped).await;
    assert_eq!(run["status"], "halted", "{run:#}");
    assert!(never_started(&run, "a"), "{run:#}");
}

/// CORE-732: stopped while it is cloned on the Runner it was just given, the
/// Run never went there: that Runner frees it, and the Run does not name it.
#[tokio::test]
async fn a_waiting_run_stopped_while_it_is_cloned_names_no_runner() {
    let root = seeded();
    let f = daemon_at(root.path(), Answer::Wait, true).await;
    let run_id = waiting_run(&f.daemon, root.path()).await;
    f.control.runners.clone_as(120_000, None);
    f.control.runners.answer(Answer::Runner);
    f.control.runners.place_freed();
    // Its branch is pushed for the clone, which is held.
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    while remote_branch(root.path(), &run_id).is_none() {
        assert!(std::time::Instant::now() < deadline, "never cloned");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let resp = reqwest::Client::new()
        .post(format!("{}/runs/{run_id}/commands", f.daemon.url()))
        .json(&json!({ "kind": "cancel_run" }))
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success(), "{}", resp.status());

    f.control.runners.clone_as(0, None);
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    while !f.control.runners.forgotten().contains(&run_id) {
        assert!(std::time::Instant::now() < deadline, "never freed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let run = run_state(&f.daemon, &run_id).await;
    assert_eq!(run["status"], "halted", "{run:#}");
    assert!(run["runner"].is_null(), "{run:#}");
    assert!(run["runner_workspace"].is_null(), "{run:#}");
    assert_eq!(run["never_had_a_runner"], true, "{run:#}");
    let log = events(&f.daemon, &run_id).await;
    assert!(log.iter().all(|e| e["kind"] != "run_assigned"), "{log:#?}");
}

// A reason that ends with a full stop: the sentence has no second one.
const REASON: &str = "no test Runner carries this Run.";
const REMEDY: &str = "Ask an Administrator to add one.";

fn refusing() -> Answer {
    Answer::Refuse(AssignmentRefusal::new(REFUSAL_CODE, REASON).with_remedy(REMEDY))
}

#[tokio::test]
async fn a_refused_run_is_not_created_and_says_why_over_http_and_the_cli() {
    let root = seeded();
    let f = daemon_at(root.path(), refusing(), true).await;
    let (status, body) = post_run(&f.daemon, root.path()).await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["code"], "run_refused", "{body}");
    assert_eq!(body["refusal"]["code"], REFUSAL_CODE, "{body}");
    assert_eq!(body["refusal"]["remedy"], REMEDY, "{body}");
    let sentence = format!("The Run is refused: {REASON} {REMEDY}");
    assert_eq!(body["error"], sentence, "{body}");
    let asked = f.control.runners.requests();
    let refused = asked[0].run_id.clone();
    assert_eq!(f.daemon.get_json("/runs").await, json!([]), "no Run");
    assert_eq!(remote_branch(root.path(), &refused), None);
    assert!(!f
        .daemon
        .repo_root()
        .join(".pdo/runs")
        .join(&refused)
        .exists());

    // The CLI exits 5 with the same sentence.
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
                "--target-repo",
            ])
            .arg(target)
            .env("PDO_DAEMON_URL", url)
            .env_remove("PDO_RUN_ID")
            .env_remove("PDO_NODE_ID")
            .output()
            .unwrap()
    })
    .await
    .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(5), "{stderr}");
    assert!(stderr.contains(&format!("error: {sentence}")), "{stderr}");
    assert_eq!(f.daemon.get_json("/runs").await, json!([]), "no Run");
}

/// A refusal that says it holds for a sandboxed Run: the Sandbox chosen by
/// hand is no way around it.
#[tokio::test]
async fn a_run_in_a_chosen_sandbox_is_refused_when_the_refusal_holds_for_it() {
    let root = seeded();
    let refusal = AssignmentRefusal::new(REFUSAL_CODE, REASON)
        .with_remedy(REMEDY)
        .for_sandboxed_too();
    let f = daemon_at(root.path(), Answer::Refuse(refusal), false).await;
    let (status, body) = post_run_in(&f.daemon, root.path(), Some("full")).await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["code"], "run_refused", "{body}");
    assert_eq!(body["refusal"]["remedy"], REMEDY, "{body}");
    let asked = f.control.runners.requests();
    assert!(asked[0].sandboxed, "{asked:?}");
    assert_eq!(f.daemon.get_json("/runs").await, json!([]), "no Run");
}

#[tokio::test]
async fn a_refused_fire_of_a_trigger_is_refused_with_its_reason() {
    let root = seeded();
    let f = daemon_at(root.path(), refusing(), false).await;
    let client = reqwest::Client::new();
    let trigger: Value = client
        .post(format!("{}/triggers", f.daemon.url()))
        .json(&json!({
            "name": "nightly",
            "pipeline_id": PIPELINE,
            "cron": "0 3 * * *",
            "input_template": "go",
            "target_repo": root.path(),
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
    assert_eq!(fired["fired"], false, "{fired}");
    let fires = f.daemon.get_json(&format!("/triggers/{id}/fires")).await;
    assert_eq!(fires[0]["outcome"], "refused", "{fires}");
    // The provider's reason and remedy, not `The Run is refused: …`: the
    // outcome already says refused.
    assert_eq!(fires[0]["reason"], format!("{REASON} {REMEDY}"), "{fires}");
    assert_eq!(f.daemon.get_json("/runs").await, json!([]), "no Run");
}

/// A Trigger on the repository `root`, its Sandbox chosen when `sandbox` says
/// so, fired once: the fire it recorded.
async fn fire_of_trigger(daemon: &TestDaemon, root: &Path, sandbox: Option<&str>) -> Value {
    let client = reqwest::Client::new();
    let trigger: Value = client
        .post(format!("{}/triggers", daemon.url()))
        .json(&json!({
            "name": "nightly",
            "pipeline_id": PIPELINE,
            "cron": "0 3 * * *",
            "input_template": "go",
            "target_repo": root,
            "sandbox": sandbox,
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let id = trigger["id"].as_str().expect("a Trigger").to_string();
    client
        .post(format!("{}/triggers/{id}/fire", daemon.url()))
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    daemon.get_json(&format!("/triggers/{id}/fires")).await[0].clone()
}

async fn put(daemon: &TestDaemon, path: &str, body: Value) {
    let resp = reqwest::Client::new()
        .put(format!("{}{path}", daemon.url()))
        .json(&body)
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success(), "{path}: {}", resp.status());
}

#[tokio::test]
async fn without_a_sandbox_to_give_a_run_that_asks_for_one_is_refused_naming_whose_choice_it_is() {
    let root = seeded();
    let f = daemon_at(root.path(), Answer::Wait, false).await;
    let settings = f.daemon.get_json("/settings").await;
    assert_eq!(settings["sandbox_unavailable"], Value::Null);
    let why = json!({ "why": "no Runner here gives one" });
    put(&f.daemon, "/ext/test/runners/no-sandbox", why).await;
    let settings = f.daemon.get_json("/settings").await;
    assert_eq!(settings["sandbox_unavailable"], "no Runner here gives one");

    // The Run's own choice.
    let (status, body) = post_run_in(&f.daemon, root.path(), Some("full")).await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["code"], "run_refused", "{body}");
    assert_eq!(body["refusal"]["code"], "no_sandbox", "{body}");
    assert_eq!(
        body["refusal"]["reason"],
        "This Run asks for a Sandbox (full), and no Runner here gives one."
    );
    assert_eq!(
        body["refusal"]["remedy"], "Set its Sandbox to « Off ».",
        "{body}"
    );

    // Its Trigger's.
    let fire = fire_of_trigger(&f.daemon, root.path(), Some("minimal")).await;
    assert_eq!(fire["outcome"], "refused", "{fire}");
    assert_eq!(
        fire["reason"],
        "This Trigger asks for a Sandbox (minimal), and no Runner here gives one. \
         Set its Sandbox to « Off »."
    );

    // The default of the instance, a Trigger's fire included.
    put(
        &f.daemon,
        "/settings",
        json!({ "default_sandbox": "minimal" }),
    )
    .await;
    let (status, body) = post_run(&f.daemon, root.path()).await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(
        body["refusal"]["reason"],
        "The default of the instance asks for a Sandbox (minimal), and no Runner here gives one."
    );
    let fire = fire_of_trigger(&f.daemon, root.path(), None).await;
    let reason = fire["reason"].as_str().unwrap_or_default();
    assert!(
        reason.starts_with("The default of the instance asks"),
        "{fire}"
    );
    assert!(reason.contains("the Sandbox of this Trigger"), "{fire}");
    assert_eq!(f.daemon.get_json("/runs").await, json!([]), "no Run");
    assert!(
        f.control.runners.requests().is_empty(),
        "refused before its Affectation"
    );

    // Out of a Sandbox it goes on as before; given again, a Sandbox is one.
    let (status, body) = post_run_in(&f.daemon, root.path(), Some("off")).await;
    assert_eq!(status, 201, "{body}");
    assert!(!f.control.runners.requests()[0].sandboxed);
}

#[tokio::test]
async fn a_waiting_run_says_why_it_waits_to_whoever_reads_it_until_it_leaves() {
    let root = seeded();
    let f = daemon_at(root.path(), Answer::Wait, false).await;
    let run_id = waiting_run(&f.daemon, root.path()).await;
    let run = run_state(&f.daemon, &run_id).await;
    assert!(run.get("waiting").is_none(), "nothing said: {run:#}");
    say_why_it_waits(
        &f.daemon,
        json!({
            "reason": "No Runner is connected.",
            "remedy": "It starts by itself.",
            "link": "#/ext/test/settings/page",
            "link_label": "Open Runners",
        }),
    )
    .await;
    let run = run_state(&f.daemon, &run_id).await;
    // The link stays one of the interface: the page follows it.
    assert_eq!(
        run["waiting"],
        json!({
            "reason": "No Runner is connected.",
            "remedy": "It starts by itself.",
            "link": "#/ext/test/settings/page",
            "link_label": "Open Runners",
        })
    );
    let readers = f.control.runners.wait_readers();
    assert!(
        readers
            .iter()
            .all(|(run, reader)| run == &run_id && reader.is_some()),
        "{readers:?}"
    );

    f.control.runners.answer(Answer::Embedded);
    f.control.runners.place_freed();
    let run = until_done(&f.daemon, &run_id).await;
    assert!(run.get("waiting").is_none(), "{run:#}");
}

#[tokio::test]
async fn while_the_embedded_runner_takes_no_run_none_falls_back_there() {
    let root = seeded();
    let f = daemon_at(root.path(), Answer::Runner, true).await;
    crate::common::flow::git(root.path(), &["remote", "remove", "origin"]);
    let why = json!({ "why": "no Runner here gives one" });
    put(&f.daemon, "/ext/test/runners/no-sandbox", why).await;

    // Its Runner cannot clone it, and the embedded one does not take it.
    let (status, body) = post_run(&f.daemon, root.path()).await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["refusal"]["code"], "not_hosted", "{body}");
    let reason = body["refusal"]["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("has no `origin` remote"), "{body}");
    assert_eq!(f.control.runners.forgotten().len(), 1, "its place is freed");

    // Without a repository, it needs none: the provided Runner runs it.
    let client = reqwest::Client::new();
    let project: Value = client
        .post(format!("{}/projects", f.daemon.url()))
        .json(&json!({ "name": "Watch", "members": [root.path()] }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let resp = client
        .post(format!("{}/runs", f.daemon.url()))
        .json(&json!({
            "pipeline": PIPELINE,
            "input": "hello",
            "no_repo": true,
            "project_id": project["id"],
        }))
        .send()
        .await
        .unwrap();
    let status = resp.status().as_u16();
    let body: Value = resp.json().await.unwrap();
    assert_eq!(status, 201, "{body}");
    let run = until_done(&f.daemon, body["run_id"].as_str().unwrap()).await;
    assert_eq!(run["status"], "completed", "{run:#}");
    assert_eq!(run["runner"], RUNNER, "{run:#}");
}
