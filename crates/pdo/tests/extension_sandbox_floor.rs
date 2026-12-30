//! `Host::impose_sandbox`: an extension imposes the Sandbox on the Runs of the
//! embedded Runner (the Plancher imposé), on a real daemon serving the test
//! extension, also the provider of Runners:
//!
//! - it applies where the Run is placed: a Run without a choice is raised to
//!   the profile `full` on the embedded Runner, and stays `off` on a provided
//!   one; an explicit `off` waits for a provided Runner, created all the same;
//! - the three ways to create a Run (JSON, multipart, a Trigger's fire) agree;
//! - a Run without a repository follows the same rules;
//! - without Docker the raised Run fails, nothing runs on the host;
//! - lifting the floor frees the Runs it made wait.
//!
//! No real Docker: the command the daemon runs does not exist, so a Run that
//! needs a Sandbox fails its preparation.

use std::time::Duration;

use serde_json::{json, Value};

use crate::common::{ensure_pdo_on_path, TestDaemon};
use crate::provided_runner::{run_state, script, seed, wait_for, Fixture, PIPELINE, YAML};
use crate::test_extension::runners::{Answer, RunnerSetup, RUNNER};
use crate::test_extension::{Refusal, TestExtension};

const NO_DOCKER: &str = "/nonexistent/pdo-fake-docker-floor";
/// The name of the test extension's manifest.
const EXTENSION: &str = "Test extension";

struct Instance {
    /// Dropped last: the daemon works in it.
    f: Fixture,
    root: tempfile::TempDir,
}

/// A daemon without Docker over a seeded repository, its test extension
/// answering `answer`, with a Runner of its own when `runner` says so.
async fn instance(answer: Answer, runner: bool) -> Instance {
    instance_running(answer, runner, script("b")).await
}

/// [`instance`], the node `b` running `b`.
async fn instance_running(answer: Answer, runner: bool, b: String) -> Instance {
    ensure_pdo_on_path();
    let root = tempfile::tempdir().unwrap();
    seed(YAML, vec![("a", script("a")), ("b", b)])(root.path()).unwrap();
    let (extension, control) = TestExtension::new(Refusal::Nothing);
    control.runners.answer(answer);
    if runner {
        control.runners.enable(RunnerSetup::under(root.path()));
    }
    let daemon = TestDaemon::spawn_at_with_extensions_and_docker(
        root.path(),
        extension.boxed(),
        NO_DOCKER.to_string(),
    )
    .await
    .unwrap();
    Instance {
        f: Fixture { daemon, control },
        root,
    }
}

impl Instance {
    fn daemon(&self) -> &TestDaemon {
        &self.f.daemon
    }

    async fn send(&self, method: reqwest::Method, path: &str, body: Value) -> (u16, Value) {
        let resp = reqwest::Client::new()
            .request(method, format!("{}{path}", self.daemon().url()))
            .json(&body)
            .send()
            .await
            .unwrap();
        let status = resp.status().as_u16();
        (status, resp.json().await.unwrap_or(Value::Null))
    }

    /// The test extension poses the floor, or lifts it.
    async fn impose(&self, imposed: bool) {
        let floor = imposed.then_some("sandboxed");
        let (status, body) = self
            .send(
                reqwest::Method::PUT,
                "/ext/test/sandbox-floor",
                json!({ "floor": floor }),
            )
            .await;
        assert_eq!(status, 200, "{body}");
    }

    fn run_body(&self, sandbox: Option<&str>) -> Value {
        let mut body = json!({
            "pipeline": PIPELINE,
            "input": "hello",
            "target_repo": self.root.path(),
        });
        if let Some(sandbox) = sandbox {
            body["sandbox"] = json!(sandbox);
        }
        body
    }

    /// `POST /runs`, created: its answer.
    async fn create(&self, sandbox: Option<&str>) -> Value {
        let (status, body) = self
            .send(reqwest::Method::POST, "/runs", self.run_body(sandbox))
            .await;
        assert_eq!(status, 201, "{body}");
        body
    }

    /// The same Run through the `multipart/form-data` of an attachment.
    async fn create_multipart(&self, sandbox: Option<&str>) -> Value {
        const BOUNDARY: &str = "pdofloorboundary";
        let mut form = String::new();
        for (name, value) in self.run_body(sandbox).as_object().unwrap() {
            form.push_str(&format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{}\r\n",
                value.as_str().unwrap()
            ));
        }
        form.push_str(&format!("--{BOUNDARY}--\r\n"));
        let resp = reqwest::Client::new()
            .post(format!("{}/runs", self.daemon().url()))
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
        body
    }

    /// The same Run fired by a Trigger: its id.
    async fn fire(&self, sandbox: Option<&str>) -> String {
        let (_, trigger) = self
            .send(
                reqwest::Method::POST,
                "/triggers",
                json!({
                    "name": format!("nightly {sandbox:?}"),
                    "pipeline_id": PIPELINE,
                    "cron": "0 3 * * *",
                    "input_template": "go",
                    "target_repo": self.root.path(),
                    "sandbox": sandbox,
                }),
            )
            .await;
        let id = trigger["id"].as_str().expect("a Trigger").to_string();
        let (_, fired) = self
            .send(
                reqwest::Method::POST,
                &format!("/triggers/{id}/fire"),
                json!({}),
            )
            .await;
        assert_eq!(fired["fired"], true, "{fired}");
        fired["run_id"].as_str().expect("its Run").to_string()
    }

    /// `run_id` once `what` holds of it.
    async fn until(&self, run_id: &str, what: &str, holds: impl Fn(&Value) -> bool) -> Value {
        wait_for(
            self.daemon(),
            run_id,
            what,
            Duration::from_secs(60),
            |run| holds(run),
        )
        .await
    }
}

fn id_of(created: &Value) -> String {
    created["run_id"].as_str().expect("a Run").to_string()
}

fn waits(run: &Value) -> bool {
    run["status"] == "waiting_for_runner"
}

/// The Run is raised to `full`, says who imposed it, and failed for want of
/// Docker without a node started on the host.
fn assert_raised_without_docker(run: &Value) {
    assert_eq!(run["status"], "failed", "{run:#}");
    assert_eq!(run["sandbox"], "full", "{run:#}");
    assert_eq!(run["sandbox_imposed_by"], json!([EXTENSION]), "{run:#}");
    let a = &run["nodes"]["a"]["status"];
    assert!(a.is_null() || *a == "pending", "{run:#}");
}

/// The Run waits, its explicit `off` kept.
fn assert_off_waits(run: &Value) {
    assert!(waits(run), "{run:#}");
    assert_eq!(run["sandbox"], "off", "{run:#}");
    assert!(run["sandbox_imposed_by"].is_null(), "{run:#}");
}

#[tokio::test]
async fn the_settings_say_who_imposes_the_sandbox_until_it_is_lifted() {
    let i = instance(Answer::Embedded, false).await;
    let floor = || async { i.daemon().get_json("/settings").await["sandbox_floor"].clone() };
    assert_eq!(floor().await, Value::Null);
    i.impose(true).await;
    assert_eq!(
        floor().await,
        json!({ "profile": "full", "imposed_by": [{ "id": "test", "name": EXTENSION }] })
    );
    i.impose(false).await;
    assert_eq!(floor().await, Value::Null);
}

#[tokio::test]
async fn the_three_ways_to_create_a_run_apply_the_floor_alike() {
    let i = instance(Answer::Embedded, false).await;
    i.impose(true).await;

    // Nobody chose: raised on the embedded Runner, where Docker lacks.
    let unchosen = [
        id_of(&i.create(None).await),
        id_of(&i.create_multipart(None).await),
        i.fire(None).await,
    ];
    for run_id in &unchosen {
        let run = i
            .until(run_id, "the raised Run to fail", |r| {
                r["status"] == "failed"
            })
            .await;
        assert_raised_without_docker(&run);
    }

    // `off` chosen: created, and it waits.
    let json = i.create(Some("off")).await;
    let reason = json["waiting"]["reason"].as_str().unwrap_or_default();
    assert!(reason.contains(EXTENSION), "says why: {json}");
    let multipart = i.create_multipart(Some("off")).await;
    let fired = i.fire(Some("off")).await;
    for run_id in [&id_of(&json), &id_of(&multipart), &fired] {
        let run = run_state(i.daemon(), run_id).await;
        assert_off_waits(&run);
        // Its page says it too, whoever created it and each time it is read.
        assert_eq!(run["waiting"]["reason"], reason, "{run:#}");
    }

    // The provider is told the embedded Runner is out for these alone.
    let excluded: Vec<bool> =
        i.f.control
            .runners
            .requests()
            .iter()
            .filter(|r| !r.waiting)
            .map(|r| r.embedded_excluded)
            .collect();
    assert_eq!(excluded, [false, false, false, true, true, true]);
}

#[tokio::test]
async fn an_explicit_profile_is_kept_under_the_floor() {
    let i = instance(Answer::Embedded, false).await;
    i.impose(true).await;
    let run_id = id_of(&i.create(Some("minimal")).await);
    let run = i
        .until(&run_id, "the Run to fail", |r| r["status"] == "failed")
        .await;
    assert_eq!(run["sandbox"], "minimal", "{run:#}");
    assert!(run["sandbox_imposed_by"].is_null(), "{run:#}");
}

#[tokio::test]
async fn a_run_on_a_provided_runner_is_outside_the_floor() {
    let i = instance(Answer::Runner, true).await;
    i.impose(true).await;
    for sandbox in [None, Some("off")] {
        let run_id = id_of(&i.create(sandbox).await);
        let run = i
            .until(&run_id, "the Run to complete", |r| {
                r["status"] == "completed" || r["status"] == "failed"
            })
            .await;
        assert_eq!(run["status"], "completed", "{sandbox:?}: {run:#}");
        assert_eq!(run["runner"], RUNNER, "{run:#}");
        assert_eq!(run["sandbox"], "off", "{run:#}");
        assert!(run["sandbox_imposed_by"].is_null(), "{run:#}");
    }
}

#[tokio::test]
async fn a_waiting_run_is_raised_when_it_leaves_for_the_embedded_runner() {
    let i = instance(Answer::Wait, false).await;
    i.impose(true).await;
    // The `off` is the oldest: it holds back nobody.
    let off = id_of(&i.create(Some("off")).await);
    let unchosen = id_of(&i.create(None).await);
    let run = run_state(i.daemon(), &unchosen).await;
    assert!(
        waits(&run) && run["sandbox"] == "off",
        "not placed: {run:#}"
    );

    i.f.control.runners.answer(Answer::Embedded);
    i.f.control.runners.place_freed();
    let run = i
        .until(&unchosen, "the raised Run to fail", |r| {
            r["status"] == "failed"
        })
        .await;
    assert_raised_without_docker(&run);
    assert_off_waits(&run_state(i.daemon(), &off).await);
}

#[tokio::test]
async fn a_waiting_off_leaves_for_a_provided_runner() {
    let i = instance(Answer::Embedded, true).await;
    i.impose(true).await;
    let run_id = id_of(&i.create(Some("off")).await);
    assert_off_waits(&run_state(i.daemon(), &run_id).await);

    i.f.control.runners.answer(Answer::Runner);
    i.f.control.runners.place_freed();
    let run = i
        .until(&run_id, "the Run to complete", |r| {
            r["status"] == "completed" || r["status"] == "failed"
        })
        .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    assert_eq!(run["runner"], RUNNER, "{run:#}");
}

#[tokio::test]
async fn a_run_without_a_repository_is_raised_on_the_embedded_runner_and_its_off_goes_to_another() {
    let i = instance(Answer::Embedded, true).await;
    i.impose(true).await;
    let project = crate::provided_runner_no_repository::project(i.daemon()).await;
    let create = async |sandbox: Option<&str>| {
        let mut body = i.run_body(sandbox);
        body.as_object_mut().unwrap().remove("target_repo");
        body["no_repo"] = json!(true);
        body["project_id"] = json!(project);
        let (status, created) = i.send(reqwest::Method::POST, "/runs", body).await;
        assert_eq!(status, 201, "{created}");
        id_of(&created)
    };
    let off = create(Some("off")).await;
    assert_off_waits(&run_state(i.daemon(), &off).await);
    let unchosen = create(None).await;
    let run = i
        .until(&unchosen, "the raised Run to fail", |r| {
            r["status"] == "failed"
        })
        .await;
    assert_raised_without_docker(&run);
    assert_off_waits(&run_state(i.daemon(), &off).await);

    i.f.control.runners.answer(Answer::Runner);
    i.f.control.runners.place_freed();
    let run = i
        .until(&off, "the Run to complete", |r| {
            r["status"] == "completed" || r["status"] == "failed"
        })
        .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    assert_eq!(run["runner"], RUNNER, "{run:#}");
    assert_eq!(run["sandbox"], "off", "{run:#}");
}

#[tokio::test]
async fn lifting_the_floor_starts_the_runs_it_made_wait_on_the_host() {
    let i = instance(Answer::Embedded, false).await;
    i.impose(true).await;
    let run_id = id_of(&i.create(Some("off")).await);
    assert_off_waits(&run_state(i.daemon(), &run_id).await);

    i.impose(false).await;
    let run = i
        .until(&run_id, "the Run to complete", |r| {
            r["status"] == "completed" || r["status"] == "failed"
        })
        .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    assert_eq!(run["sandbox"], "off", "{run:#}");
    assert!(run["runner"].is_null(), "{run:#}");
}

#[tokio::test]
async fn a_run_whose_runner_is_lost_does_not_come_back_on_the_host() {
    // `b` waits for ever on the Runner.
    let stuck = "#!/usr/bin/env bash\ncase \"$(pwd)\" in *runner-root*) sleep 600;; esac\n\
                 echo done > \"$PDO_OUTPUT_OUT\"\n";
    let i = instance_running(Answer::Runner, true, stuck.to_string()).await;
    i.impose(true).await;
    let run_id = id_of(&i.create(None).await);
    i.until(&run_id, "b running", |r| {
        r["nodes"]["b"]["status"] == "running"
    })
    .await;
    i.f.control.runners.kill(RUNNER);
    i.until(&run_id, "b interrupted", |r| {
        r["nodes"]["b"]["status"] == "interrupted"
    })
    .await;

    // Its provider answers « embedded »: refused, the node stays relaunchable.
    let commands = format!("/runs/{run_id}/commands");
    let recover = || {
        i.send(
            reqwest::Method::POST,
            &commands,
            json!({ "kind": "recover_node", "node_id": "b", "iter": 1 }),
        )
    };
    let (status, body) = recover().await;
    assert!(status >= 400, "{status} {body}");
    assert!(body.to_string().contains(EXTENSION), "says why: {body}");
    let asked = i.f.control.runners.requests().last().cloned().unwrap();
    assert!(asked.relaunch_of.is_some() && asked.embedded_excluded);
    let run = run_state(i.daemon(), &run_id).await;
    assert_eq!(run["nodes"]["b"]["status"], "interrupted", "{run:#}");

    // Lifted, it does.
    i.impose(false).await;
    let (status, body) = recover().await;
    assert!(status < 300, "{status} {body}");
    let run = i
        .until(&run_id, "the Run to complete", |r| {
            r["status"] == "completed" || r["status"] == "failed"
        })
        .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    assert!(run.get("runner").is_none(), "{run:#}");
}

#[tokio::test]
async fn retrying_a_raised_run_leaves_its_twin_without_a_choice() {
    let i = instance(Answer::Embedded, false).await;
    i.impose(true).await;
    let run_id = id_of(&i.create(None).await);
    i.until(&run_id, "the raised Run to fail", |r| {
        r["status"] == "failed"
    })
    .await;

    // The floor lifted, the twin runs where the first was meant to.
    i.impose(false).await;
    let (status, twin) = i
        .send(
            reqwest::Method::POST,
            &format!("/runs/{run_id}/commands"),
            json!({ "kind": "retry_all" }),
        )
        .await;
    assert!(status < 300, "{status} {twin}");
    let twin = twin["run_id"].as_str().expect("the twin").to_string();
    let run = i
        .until(&twin, "the twin to complete", |r| {
            r["status"] == "completed" || r["status"] == "failed"
        })
        .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    assert_eq!(run["sandbox"], "off", "{run:#}");
}

#[tokio::test]
async fn an_unknown_floor_is_refused_by_the_fixture_and_poses_nothing() {
    let i = instance(Answer::Embedded, false).await;
    let (status, _) = i
        .send(
            reqwest::Method::PUT,
            "/ext/test/sandbox-floor",
            json!({ "floor": "bunker" }),
        )
        .await;
    assert_eq!(status, 400);
    let settings = i.daemon().get_json("/settings").await;
    assert_eq!(settings["sandbox_floor"], Value::Null);
}
