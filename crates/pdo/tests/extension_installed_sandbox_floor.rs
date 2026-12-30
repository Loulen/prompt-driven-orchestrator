//! The Plancher imposé of the Sandbox (`Host::impose_sandbox`) posed by an
//! **installed** extension, from its `start`, on a real daemon:
//!
//! - it holds as soon as the extension is installed, and after each restart of
//!   its process: `start` may call the Host;
//! - the daemon restarted has it from its first placement, before the
//!   extension's process answers: a Run it makes wait never slips to the host;
//! - lifted, or its extension removed, it does not come back with the daemon.
//!
//! What the floor does to a Run is `extension_sandbox_floor.rs`.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use crate::common::{ensure_pdo_on_path, TestDaemon};
use crate::extension_installed::{
    eventually_in_state, example, extensions, install, remove, stage, staging_area,
};
use crate::provided_runner::{run_state, script, seed, wait_for, PIPELINE, YAML};

/// The test extension poses the floor in its `start`.
const POSED_AT_START: &[(&str, &str)] = &[("PDO_TEST_SANDBOX_FLOOR", "sandboxed")];

/// An instance a daemon is restarted over: its repository and its home.
struct Instance {
    root: tempfile::TempDir,
}

impl Instance {
    fn new() -> Self {
        ensure_pdo_on_path();
        let root = tempfile::tempdir().unwrap();
        seed(YAML, vec![("a", script("a")), ("b", script("b"))])(root.path()).unwrap();
        Self { root }
    }

    async fn daemon(&self) -> TestDaemon {
        TestDaemon::spawn_at_in_home(self.root.path(), &self.root.path().join("home"), vec![])
            .await
            .unwrap()
    }

    /// `POST /runs` with an explicit `off`: the id of the Run.
    async fn create_off(&self, daemon: &TestDaemon) -> String {
        let (status, body) = send(
            daemon,
            reqwest::Method::POST,
            "/runs",
            json!({
                "pipeline": PIPELINE,
                "input": "hello",
                "target_repo": self.root.path(),
                "sandbox": "off",
            }),
        )
        .await;
        assert_eq!(status, 201, "{body}");
        body["run_id"].as_str().expect("a Run").to_string()
    }
}

async fn send(
    daemon: &TestDaemon,
    method: reqwest::Method,
    path: &str,
    body: Value,
) -> (u16, Value) {
    let response = reqwest::Client::new()
        .request(method, format!("{}{path}", daemon.url()))
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = response.status().as_u16();
    (status, response.json().await.unwrap_or(Value::Null))
}

async fn floor(daemon: &TestDaemon) -> Value {
    daemon.get_json("/settings").await["sandbox_floor"].clone()
}

fn posed() -> Value {
    json!({ "profile": "full", "imposed_by": [{ "id": "test", "name": "Test extension" }] })
}

async fn lift(daemon: &TestDaemon) {
    let (status, body) = send(
        daemon,
        reqwest::Method::PUT,
        "/ext/test/sandbox-floor",
        json!({ "floor": null }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
}

/// The test extension posing the floor at its start, whose process does not
/// answer while the file `gate` exists.
fn stage_gated(area: &Path, gate: &Path) -> PathBuf {
    let folder = area.join("gated");
    std::fs::create_dir_all(&folder).unwrap();
    let executable = folder.join("extension");
    std::fs::write(
        &executable,
        format!(
            "#!/bin/sh\nwhile [ -e '{}' ]; do sleep 0.05; done\n\
             PDO_TEST_SANDBOX_FLOOR=sandboxed exec '{}'\n",
            gate.display(),
            example("test_extension").display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();
    folder
}

#[tokio::test(flavor = "multi_thread")]
async fn a_floor_posed_in_start_holds_once_installed_and_after_each_restart() {
    let instance = Instance::new();
    let daemon = instance.daemon().await;
    let area = staging_area();
    let folder = stage(area.path(), "ext", "test_extension", POSED_AT_START);
    let (status, view) = install(&daemon, &folder).await;
    assert_eq!(status, 201, "{view}");
    assert_eq!(floor(&daemon).await, posed(), "installed");

    // Lifted first, so that only the new `start` can have posed it.
    lift(&daemon).await;
    assert_eq!(floor(&daemon).await, Value::Null);
    let restart = "/installed-extensions/test/restart";
    let (status, view) = send(&daemon, reqwest::Method::POST, restart, json!({})).await;
    assert_eq!(status, 200, "{view}");
    assert_eq!(floor(&daemon).await, posed(), "restarted");

    // Started again after a crash.
    lift(&daemon).await;
    let pid = view["pid"].as_u64().expect("a running process");
    // SAFETY: a signal to the extension process this test started.
    unsafe { libc::kill(pid as i32, libc::SIGKILL) };
    eventually_in_state(&daemon, "restarting").await;
    eventually_in_state(&daemon, "running").await;
    assert_eq!(floor(&daemon).await, posed(), "after a crash");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_restarted_holds_the_floor_before_its_extension_answers() {
    let instance = Instance::new();
    let area = staging_area();
    let gate = area.path().join("gate");
    let folder = stage_gated(area.path(), &gate);
    let waiting = {
        let first = instance.daemon().await;
        let (status, view) = install(&first, &folder).await;
        assert_eq!(status, 201, "{view}");
        let run_id = instance.create_off(&first).await;
        assert_eq!(
            run_state(&first, &run_id).await["status"],
            "waiting_for_runner"
        );
        run_id
    };

    std::fs::write(&gate, "").unwrap();
    let second = instance.daemon().await;
    // Down, the extension refuses every read: what the daemon did meanwhile
    // shows after. It walks its queue as it starts, well within this time.
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_ne!(extensions(&second).await[0]["state"], "running");

    std::fs::remove_file(&gate).unwrap();
    eventually_in_state(&second, "running").await;
    assert_eq!(floor(&second).await, posed());
    let later = instance.create_off(&second).await;
    for run_id in [&waiting, &later] {
        let run = run_state(&second, run_id).await;
        assert_eq!(run["status"], "waiting_for_runner", "{run:#}");
    }

    // Lifted, both start on the host: nothing else held them.
    lift(&second).await;
    for run_id in [&waiting, &later] {
        let done = |run: &Value| run["status"] == "completed" || run["status"] == "failed";
        let wait = Duration::from_secs(60);
        let run = wait_for(&second, run_id, "the Run to complete", wait, done).await;
        assert_eq!(run["status"], "completed", "{run:#}");
        assert_eq!(run["sandbox"], "off", "{run:#}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_floor_lifted_or_whose_extension_is_removed_does_not_come_back_with_the_daemon() {
    let instance = Instance::new();
    let area = staging_area();
    // Its `start` poses nothing: what a daemon restarted holds is what it kept.
    let folder = stage(area.path(), "ext", "test_extension", &[]);
    let pose = json!({ "floor": "sandboxed" });
    let route = "/ext/test/sandbox-floor";
    {
        let first = instance.daemon().await;
        assert_eq!(install(&first, &folder).await.0, 201);
        let posing = send(&first, reqwest::Method::PUT, route, pose.clone());
        assert_eq!(posing.await.0, 200);
    }
    {
        // A `start` silent about it lifts nothing.
        let second = instance.daemon().await;
        eventually_in_state(&second, "running").await;
        assert_eq!(floor(&second).await, posed());
        lift(&second).await;
    }
    {
        let third = instance.daemon().await;
        eventually_in_state(&third, "running").await;
        assert_eq!(floor(&third).await, Value::Null, "lifted for good");
        let posing = send(&third, reqwest::Method::PUT, route, pose);
        assert_eq!(posing.await.0, 200);
        assert_eq!(remove(&third, "test").await, 204);
        assert_eq!(install(&third, &folder).await.0, 201);
        assert_eq!(floor(&third).await, Value::Null, "installed anew");
    }
    let fourth = instance.daemon().await;
    eventually_in_state(&fourth, "running").await;
    assert_eq!(floor(&fourth).await, Value::Null);
}
