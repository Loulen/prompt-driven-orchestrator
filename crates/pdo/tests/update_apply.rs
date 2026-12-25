//! Layer 3 — the detached update executor against a **fixture executor** (#699).
//!
//! Drives a real daemon whose `POST /update/apply` spawns a fixture script instead
//! of `sh <generated script>`, so nothing here touches brew, systemd or the installed
//! binary. The fixture logs the plan it received (the env the daemon hands the
//! executor) — that is the AC: « the fixture executor receives the expected command
//! for `homebrew` and for `script` ». The generated script is still written beside
//! the log, so its shape (service reinstall + restart vs. kill + relaunch with the
//! same port) is asserted on disk.
//!
//! What is proven (ADR-0004 — an AC closes at layer ≥ 3):
//!   1. apply answers 202 AT ONCE with an attempt id; the log is created; the
//!      fixture received `brew update && brew upgrade Loulen/tap/pdo`; the attempt
//!      is visible in `GET /update` and ends `succeeded` with exit 0;
//!   2. `script` method, unsupervised: the installer re-run, and a script that stops
//!      the daemon by pid then relaunches `daemon --port <same port>`;
//!   3. `unknown` method: apply refused 409 with a reason, `can_apply=false` on the
//!      read, nothing journaled;
//!   4. a non-zero executor exit is recorded (`failed`, exit code) and a new apply
//!      is allowed afterwards; the log is served as text;
//!   5. active Runs never block: the count is reported, apply still answers 202;
//!   6. **really detached**: a REAL `pdo daemon` binary is SIGKILLed right after
//!      apply; the fixture finishes on its own and its late line lands in the log;
//!   7. **Retour automatique**: a REAL `pdo daemon` whose update command puts a
//!      binary that does not start (and garbles the database) comes back on its
//!      own binary and data, the attempt `failed` + rolled back with its reason;
//!      behind Homebrew's link, the link stays and its file is restored.
//!
//! The REAL daemons live in a [`Home`] that stops them, the relaunched one
//! included, before its folder goes: once a test ends, passed or panicked,
//! nothing runs under it.

use crate::common::TestDaemon;
use crate::test_extension::reaper;
use pdo_platform::domain::install::{InstallMethod, Supervision};
use std::path::Path;
use std::time::{Duration, Instant};

/// A fixture executor: echo the plan (stdout is the attempt's log), then exit as
/// told. `$1` is the generated script path.
fn fixture(dir: &Path, name: &str, body: &str) -> String {
    let path = dir.join(name);
    std::fs::write(
        &path,
        format!(
            "#!/bin/sh\n\
             echo \"fixture-start\"\n\
             echo \"cmd=$PDO_UPDATE_COMMAND\"\n\
             echo \"method=$PDO_UPDATE_METHOD\"\n\
             echo \"supervision=$PDO_UPDATE_SUPERVISION\"\n\
             echo \"port=$PDO_UPDATE_PORT\"\n\
             echo \"relaunch=$PDO_UPDATE_RELAUNCH\"\n\
             echo \"script=$1\"\n\
             {body}\n"
        ),
    )
    .unwrap();
    format!("sh {}", path.display())
}

/// A fixture's body: exit 0 once [`release`]d, or once the test ended (its folder gone).
const HELD: &str = "dir=$(dirname \"$1\")\n\
     while [ -d \"$dir\" ] && [ ! -e \"$dir/go\" ]; do sleep 0.05; done\nexit 0";

/// Let the [`HELD`] fixture of `daemon` go: the file is beside its script.
fn release(daemon: &TestDaemon) {
    std::fs::write(daemon.repo_root().join(".pdo/update/go"), "").unwrap();
}

fn seed(_repo: &Path) -> anyhow::Result<()> {
    Ok(())
}

async fn update_json(daemon: &TestDaemon) -> serde_json::Value {
    reqwest::get(format!("{}/update", daemon.url()))
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

async fn apply(daemon: &TestDaemon) -> reqwest::Response {
    reqwest::Client::new()
        .post(format!("{}/update/apply", daemon.url()))
        .send()
        .await
        .unwrap()
}

async fn wait_for_status(daemon: &TestDaemon, id: &str, status: &str) -> serde_json::Value {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let body = update_json(daemon).await;
        let a = &body["last_attempt"];
        if a["attempt_id"] == id && a["status"] == status {
            return a.clone();
        }
        assert!(
            Instant::now() < deadline,
            "attempt {id} never reached `{status}`: {body}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn read_log(daemon: &TestDaemon, id: &str) -> String {
    std::fs::read_to_string(daemon.repo_root().join(format!(".pdo/update/{id}.log")))
        .unwrap_or_default()
}

fn read_script(daemon: &TestDaemon, id: &str) -> String {
    std::fs::read_to_string(daemon.repo_root().join(format!(".pdo/update/{id}.sh"))).unwrap()
}

#[tokio::test]
async fn apply_homebrew_answers_at_once_and_the_fixture_receives_the_brew_command() {
    // The fixture outlives the request: an apply that waited for it would answer
    // `succeeded`, not `running`. No wall-clock bound: one flakes under a loaded
    // test run and proves nothing against an executor that exits at once.
    let daemon = spawn(InstallMethod::Homebrew, Supervision::Systemd, HELD).await;

    // Before: the read reports the gate open and no attempt yet.
    let before = update_json(&daemon).await;
    assert_eq!(before["install_method"], "homebrew");
    assert_eq!(before["can_apply"], true);
    assert_eq!(before["apply_blocked_reason"], serde_json::Value::Null);
    assert_eq!(before["last_attempt"], serde_json::Value::Null);
    assert_eq!(before["active_runs"], 0);

    let resp = apply(&daemon).await;
    assert_eq!(resp.status(), 202, "apply answers immediately");
    let body: serde_json::Value = resp.json().await.unwrap();
    let id = body["attempt_id"].as_str().unwrap().to_string();
    assert!(!id.is_empty());
    assert_eq!(
        body["status"], "running",
        "apply must not wait for the executor"
    );
    assert_eq!(
        body["command"],
        "brew update && brew upgrade Loulen/tap/pdo"
    );
    assert_eq!(body["from_version"], env!("CARGO_PKG_VERSION"));

    // The attempt ends: exit 0 recorded by the daemon that outlived the fixture.
    release(&daemon);
    let attempt = wait_for_status(&daemon, &id, "succeeded").await;
    assert_eq!(attempt["exit_code"], 0);
    assert_eq!(attempt["method"], "homebrew");
    assert_eq!(attempt["supervision"], "systemd");
    assert!(attempt["finished_at"].as_str().is_some());

    // The journal: the fixture got the homebrew command, the port, the plan.
    let log = read_log(&daemon, &id);
    assert!(
        log.contains("fixture-start"),
        "log created and written: {log}"
    );
    assert!(
        log.contains("cmd=brew update && brew upgrade Loulen/tap/pdo"),
        "the executor receives the method's command: {log}"
    );
    assert!(log.contains("method=homebrew"));
    assert!(log.contains("supervision=systemd"));
    assert!(log.contains(&format!("port={}", daemon.addr.port())));

    // The generated script (what production runs) refreshes the unit through the
    // binary path, then restarts the service — no kill/relaunch when supervised,
    // and `service install` (its port check) only in the rollback.
    let script = read_script(&daemon, &id);
    assert!(script.contains("brew update && brew upgrade Loulen/tap/pdo"));
    assert!(
        script.contains(&format!("service refresh --port {}", daemon.addr.port())),
        "the unit refreshed with the daemon's port:\n{script}"
    );
    let rollback = &script[script.find("rollback() {").unwrap()..];
    let rollback = &rollback[..rollback.find("\n}\n").unwrap()];
    assert_eq!(
        script.matches("service install").count(),
        rollback.matches("service install").count(),
        "no service install outside the rollback:\n{script}"
    );
    assert!(script.contains("systemctl --user restart pdo"));
    assert!(!script.contains(&format!("stop_pid {}", std::process::id())));

    // Served as text for the Settings « View log ».
    let resp = reqwest::get(format!("{}/update/attempts/{id}/log", daemon.url()))
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    assert!(resp
        .headers()
        .get("content-type")
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("text/plain"));
    assert!(resp.text().await.unwrap().contains("cmd=brew update"));
}

/// Spawn with a fixture whose path is known before the daemon boots.
async fn spawn(method: InstallMethod, supervision: Supervision, body: &str) -> TestDaemon {
    let fixture_dir = tempfile::tempdir().unwrap();
    let cmd = fixture(fixture_dir.path(), "executor.sh", body);
    // Keep the fixture alive for the daemon's whole life.
    Box::leak(Box::new(fixture_dir));
    TestDaemon::spawn_with_update_executor(seed, cmd, method, supervision)
        .await
        .unwrap()
}

#[tokio::test]
async fn apply_script_method_unsupervised_relaunches_the_daemon_with_the_same_port() {
    let daemon = spawn(InstallMethod::Script, Supervision::None, "exit 0").await;
    let resp = apply(&daemon).await;
    assert_eq!(resp.status(), 202);
    let id = resp.json::<serde_json::Value>().await.unwrap()["attempt_id"]
        .as_str()
        .unwrap()
        .to_string();
    wait_for_status(&daemon, &id, "succeeded").await;

    let log = read_log(&daemon, &id);
    assert!(
        log.contains("cmd=curl --proto '=https' --tlsv1.2 -LsSf"),
        "the executor receives the installer re-run: {log}"
    );
    assert!(log.contains("pdo-daemon-installer.sh | sh"));
    assert!(log.contains("method=script"));
    assert!(log.contains("supervision=none"));
    let port = daemon.addr.port();
    assert!(
        log.contains(&format!("daemon --port {port}")),
        "relaunch carries the same port: {log}"
    );

    let script = read_script(&daemon, &id);
    assert!(script.contains(&format!("stop_pid {}", std::process::id())));
    assert!(
        script.contains(&format!("daemon --port {port}")),
        "same arguments (port):\n{script}"
    );
    assert!(
        !script.contains("service install"),
        "no unit when unsupervised"
    );
    assert!(!script.contains("systemctl"));
}

#[tokio::test]
async fn unknown_method_is_refused_with_the_reason_and_the_manual_command() {
    let daemon = spawn(InstallMethod::Unknown, Supervision::None, "exit 0").await;
    let before = update_json(&daemon).await;
    assert_eq!(before["install_method"], "unknown");
    assert_eq!(before["can_apply"], false);
    assert!(before["apply_blocked_reason"]
        .as_str()
        .unwrap()
        .contains("Install method not detected"));

    let resp = apply(&daemon).await;
    assert_eq!(resp.status(), 409);
    let body: serde_json::Value = resp.json().await.unwrap();
    assert!(body["error"]
        .as_str()
        .unwrap()
        .contains("Install method not detected"));
    assert_eq!(body["install_method"], "unknown");
    assert!(body["manual_command"]
        .as_str()
        .unwrap()
        .starts_with("Build from source"));
    // Only the daemon's readiness marker (written at boot) is there: no
    // attempt, no script, no log, no snapshot.
    let journaled: Vec<String> = std::fs::read_dir(daemon.repo_root().join(".pdo/update"))
        .map(|dir| {
            dir.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|name| !(name.starts_with("daemon-") && name.ends_with(".json")))
                .collect()
        })
        .unwrap_or_default();
    assert!(
        journaled.is_empty(),
        "nothing journaled on a refusal: {journaled:?}"
    );
    assert_eq!(
        update_json(&daemon).await["last_attempt"],
        serde_json::Value::Null
    );
}

#[tokio::test]
async fn a_failed_executor_is_recorded_with_its_exit_code_and_does_not_block_a_retry() {
    let daemon = spawn(
        InstallMethod::Homebrew,
        Supervision::None,
        "echo 'Error: brew upgrade failed' >&2\nexit 3",
    )
    .await;
    let resp = apply(&daemon).await;
    assert_eq!(resp.status(), 202);
    let id = resp.json::<serde_json::Value>().await.unwrap()["attempt_id"]
        .as_str()
        .unwrap()
        .to_string();
    let attempt = wait_for_status(&daemon, &id, "failed").await;
    assert_eq!(attempt["exit_code"], 3);
    assert!(attempt["finished_at"].as_str().is_some());
    let log = read_log(&daemon, &id);
    assert!(
        log.contains("brew upgrade failed"),
        "stderr in the journal: {log}"
    );

    // The gate reopens: a failed attempt is not a running one.
    let body = update_json(&daemon).await;
    assert_eq!(body["can_apply"], true);
    let resp = apply(&daemon).await;
    assert_eq!(resp.status(), 202);
    let id2 = resp.json::<serde_json::Value>().await.unwrap()["attempt_id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_ne!(id, id2);
    wait_for_status(&daemon, &id2, "failed").await;

    // Unknown attempt id: 404, not a panic; bad id: 400.
    let resp = reqwest::get(format!("{}/update/attempts/nope-000000/log", daemon.url()))
        .await
        .unwrap();
    assert_eq!(resp.status(), 404);
    // The answer names the attempt asked for (CORE-232).
    assert_eq!(
        resp.text().await.unwrap(),
        "no log for the update attempt nope-000000"
    );
    let resp = reqwest::get(format!("{}/update/attempts/..%2Fx/log", daemon.url()))
        .await
        .unwrap();
    assert!(resp.status() == 400 || resp.status() == 404);
}

#[tokio::test]
async fn a_running_attempt_makes_a_second_apply_answer_409() {
    let daemon = spawn(InstallMethod::Homebrew, Supervision::None, HELD).await;
    let resp = apply(&daemon).await;
    assert_eq!(resp.status(), 202);
    let id = resp.json::<serde_json::Value>().await.unwrap()["attempt_id"]
        .as_str()
        .unwrap()
        .to_string();
    let body = update_json(&daemon).await;
    assert_eq!(body["can_apply"], false);
    assert!(body["apply_blocked_reason"].as_str().unwrap().contains(&id));
    let resp = apply(&daemon).await;
    assert_eq!(resp.status(), 409);
    release(&daemon);
    wait_for_status(&daemon, &id, "succeeded").await;
    assert_eq!(update_json(&daemon).await["can_apply"], true);
}

const PIPELINE_YAML: &str = r#"
name: update-live
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: solo
    name: solo
    type: agent
    isolated_worktree: false
    inputs:
      - name: in
    outputs:
      - name: out
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: solo, port: in }
"#;

fn seed_pipeline(repo: &Path) -> anyhow::Result<()> {
    let pipelines_dir = repo.join(".pdo").join("pipelines");
    std::fs::create_dir_all(&pipelines_dir)?;
    std::fs::write(pipelines_dir.join("update-live.yaml"), PIPELINE_YAML)?;
    let run = |args: &[&str]| -> anyhow::Result<()> {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(repo)
            .output()?;
        anyhow::ensure!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        Ok(())
    };
    run(&["init", "-q", "-b", "main"])?;
    run(&["config", "user.email", "test@example.com"])?;
    run(&["config", "user.name", "Test"])?;
    run(&["config", "commit.gpgsign", "false"])?;
    std::fs::write(repo.join(".gitignore"), ".pdo/runs/\n")?;
    run(&["add", "."])?;
    run(&["commit", "-q", "-m", "init"])?;
    Ok(())
}

#[tokio::test]
async fn active_runs_are_counted_and_never_block_apply() {
    let fixture_dir = tempfile::tempdir().unwrap();
    let cmd = fixture(fixture_dir.path(), "executor.sh", "exit 0");
    let daemon = TestDaemon::spawn_with_update_executor(
        seed_pipeline,
        cmd,
        InstallMethod::Homebrew,
        Supervision::Systemd,
    )
    .await
    .unwrap();

    let resp = reqwest::Client::new()
        .post(format!("{}/runs", daemon.url()))
        .json(&serde_json::json!({
            "pipeline": "update-live",
            "input": "hello",
            "target_repo": daemon.target_repo(),
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 201);
    tokio::time::sleep(Duration::from_millis(300)).await;

    let body = update_json(&daemon).await;
    assert_eq!(body["active_runs"], 1, "the confirm dialog's count: {body}");
    assert_eq!(body["can_apply"], true, "active Runs warn, never block");

    let resp = apply(&daemon).await;
    assert_eq!(resp.status(), 202, "never refused for active Runs");
    let id = resp.json::<serde_json::Value>().await.unwrap()["attempt_id"]
        .as_str()
        .unwrap()
        .to_string();
    wait_for_status(&daemon, &id, "succeeded").await;
}

/// The one test that needs a REAL `pdo daemon` process (in-process daemons share the
/// test process, whose death cannot be staged): SIGKILL the daemon right after apply
/// and prove the executor, spawned in its own session, finishes and journals anyway.
#[tokio::test]
async fn the_executor_survives_the_daemon_death() {
    let home = Home::new();
    let cmd = fixture(
        home.path(),
        "executor.sh",
        "sleep 1.5\necho \"detached-done\"\nexit 0",
    );
    // A free port for the real daemon.
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_pdo"))
        .args(["daemon", "--port", &port.to_string()])
        .current_dir(home.path())
        .env("HOME", home.path())
        .env("PDO_UPDATE_EXECUTOR", &cmd)
        .env("PDO_INSTALL_METHOD", "homebrew")
        // No egress and a passive daemon: this test is about process lifetime.
        .env("PDO_UPDATE_CHECK", "0")
        .env("PDO_PRICE_SYNC", "off")
        .env("PDO_DAEMON_NO_CLEANUP", "1")
        .env_remove("PDO_NODE_ID")
        .env_remove("INVOCATION_ID")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn the real pdo binary");

    let base = format!("http://127.0.0.1:{port}");
    // A REAL process booting (sqlite, boot recovery, embedded UI) next to the
    // hundreds of in-process daemons of the parallel suite: give it a wide berth.
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        if let Ok(r) = reqwest::get(format!("{base}/sessions")).await {
            if r.status().is_success() {
                break;
            }
        }
        assert!(Instant::now() < deadline, "the real daemon never answered");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    let status = reqwest::get(format!("{base}/update"))
        .await
        .unwrap()
        .json::<serde_json::Value>()
        .await
        .unwrap();
    assert_eq!(
        status["install_method"], "homebrew",
        "PDO_INSTALL_METHOD honoured"
    );

    let resp = reqwest::Client::new()
        .post(format!("{base}/update/apply"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 202);
    let id = resp.json::<serde_json::Value>().await.unwrap()["attempt_id"]
        .as_str()
        .unwrap()
        .to_string();

    // The daemon dies NOW — before the fixture's 1.5 s sleep ends.
    child.kill().unwrap();
    let _ = child.wait();

    let log_path = home.path().join(format!(".pdo/update/{id}.log"));
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let log = std::fs::read_to_string(&log_path).unwrap_or_default();
        if log.contains("detached-done") {
            assert!(log.contains("cmd=brew update && brew upgrade Loulen/tap/pdo"));
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the executor did not survive the daemon: {log}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // The record the daemon wrote at spawn time is still there (`running`: the
    // fixture, unlike the real script, does not close it — production's script
    // owns the end state precisely because the daemon is gone).
    let record: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(home.path().join(".pdo/update/last-attempt.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(record["attempt_id"], id);
    home.assert_nothing_survives();
}

/// The temporary home of REAL daemons. When it goes, before its folder,
/// every process whose executable or working directory is under it is
/// killed: the daemons, the one an update relaunched detached in its own
/// session included, and an update executor. Without `/proc`, the daemons
/// its readiness markers name.
struct Home(tempfile::TempDir);

impl Home {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn path(&self) -> &Path {
        self.0.path()
    }

    /// Stop what runs from this home, then check that nothing does.
    fn assert_nothing_survives(&self) {
        self.stop();
        let left = reaper::processes_under(self.path());
        assert!(left.is_empty(), "processes left under the home: {left:?}");
    }

    fn stop(&self) {
        // Where `/proc` tells what runs under the home, a marker's pid,
        // perhaps of a daemon long gone and reused since, is not needed.
        if !cfg!(target_os = "linux") {
            self.kill_marked();
        }
        reaper::kill_under(self.path());
    }

    fn kill_marked(&self) {
        let markers = std::fs::read_dir(self.path().join(".pdo/update"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                name.starts_with("daemon-") && name.ends_with(".json")
            });
        for marker in markers {
            let pid = std::fs::read_to_string(marker.path())
                .ok()
                .and_then(|text| serde_json::from_str::<serde_json::Value>(text.trim()).ok())
                .and_then(|v| v["pid"].as_u64())
                .and_then(|pid| u32::try_from(pid).ok());
            if let Some(pid) = pid {
                reaper::kill(pid);
            }
        }
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        self.stop();
    }
}

/// A REAL `pdo daemon` from a copy of the binary under `home/bin/pdo`,
/// unsupervised, whose Update runs `upgrade` and waits `verify` seconds.
///
/// `upgrade` waits for [`RealDaemon::apply`] to have its answer: these commands
/// end in milliseconds, and the executor stops the daemon right after, on a
/// loaded machine before it wrote its `202`.
struct RealDaemon {
    home: Home,
    bin: std::path::PathBuf,
    base: String,
    marker: std::path::PathBuf,
    first_pid: u32,
}

impl RealDaemon {
    async fn start(upgrade: impl Fn(&Path, &Path) -> String, verify: u64) -> Self {
        let home = Home::new();
        let bin = home.path().join("bin/pdo");
        std::fs::create_dir_all(bin.parent().unwrap()).unwrap();
        std::fs::copy(env!("CARGO_BIN_EXE_pdo"), &bin).unwrap();
        let upgrade = format!(
            "while [ -d {home} ] && [ ! -e {home}/answered ]; do sleep 0.05; done; {}",
            upgrade(home.path(), &bin),
            home = home.path().display()
        );
        let port = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        let marker = home.path().join(format!(".pdo/update/daemon-{port}.json"));
        let mut child = std::process::Command::new(&bin)
            .args(["daemon", "--port", &port.to_string()])
            .current_dir(home.path())
            .env("HOME", home.path())
            .env("PDO_UPDATE_UPGRADE_COMMAND", &upgrade)
            .env("PDO_UPDATE_VERIFY_TIMEOUT", verify.to_string())
            .env("PDO_UPDATE_CHECK", "0")
            .env("PDO_PRICE_SYNC", "off")
            .env("PDO_DAEMON_NO_CLEANUP", "1")
            .env_remove("PDO_NODE_ID")
            .env_remove("INVOCATION_ID")
            .env_remove("XPC_SERVICE_NAME")
            .env_remove("PDO_UPDATE_EXECUTOR")
            .env_remove("PDO_UPDATE_INSTALLED_VERSION")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn the copied pdo binary");
        let first_pid = child.id();
        // Reaped as soon as the executor stops it.
        std::thread::spawn(move || child.wait());
        let daemon = Self {
            home,
            bin,
            base: format!("http://127.0.0.1:{port}"),
            marker,
            first_pid,
        };
        let deadline = Instant::now() + Duration::from_secs(90);
        // Its marker is written just after it starts to answer: both, or an
        // apply could restart it before it announced itself.
        while daemon.status().await.is_none() || !daemon.marker.exists() {
            assert!(
                Instant::now() < deadline,
                "the real daemon never answered, or never wrote its marker"
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        // The daemon answers a moment before it writes its readiness marker.
        while !daemon.marker.exists() {
            assert!(
                Instant::now() < deadline,
                "the real daemon answers but never announced it serves"
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        daemon
    }

    async fn status(&self) -> Option<serde_json::Value> {
        reqwest::get(format!("{}/update", self.base))
            .await
            .ok()?
            .json::<serde_json::Value>()
            .await
            .ok()
    }

    async fn apply(&self) -> String {
        let resp = reqwest::Client::new()
            .post(format!("{}/update/apply", self.base))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 202);
        let body = resp.json::<serde_json::Value>().await.unwrap();
        std::fs::write(self.home.path().join("answered"), "").unwrap();
        body["attempt_id"].as_str().unwrap().to_string()
    }

    /// Wait for a daemon to answer with the attempt `id` in `status`.
    async fn wait_attempt(&self, id: &str, status: &str) -> serde_json::Value {
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            if let Some(s) = self.status().await {
                if s["last_attempt"]["attempt_id"] == id && s["last_attempt"]["status"] == status {
                    return s;
                }
            }
            let log =
                std::fs::read_to_string(self.home.path().join(format!(".pdo/update/{id}.log")))
                    .unwrap_or_default();
            assert!(
                Instant::now() < deadline,
                "the attempt never reached `{status}`:\n{log}"
            );
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    fn marker_text(&self) -> String {
        std::fs::read_to_string(&self.marker).unwrap_or_default()
    }
}

/// Write `content` as an executable beside `bin`, then move it over `bin`:
/// what an installer does (writing into a running binary fails).
fn replace_binary(bin: &Path, content: &str) -> String {
    let new = bin.with_extension("new");
    format!(
        "printf '%s\\n' {content} > {new} && chmod 755 {new} && mv -f {new} {bin}",
        content = pdo_platform::domain::update_plan::sh_quote(content),
        new = new.display(),
        bin = bin.display()
    )
}

/// The Retour automatique end to end, on the REAL binary: an unsupervised
/// daemon whose update command replaces it with a binary that does not start
/// and garbles its database. After the (shortened) verification the executor
/// puts the binary and the database back and relaunches: the daemon answers
/// again in its own version, its data intact, the attempt `failed` + rolled
/// back with its reason.
#[tokio::test]
async fn a_binary_that_does_not_start_is_rolled_back_with_its_data() {
    let daemon = RealDaemon::start(
        |home, bin| {
            format!(
                "{} && printf garbage > {}",
                replace_binary(bin, "#!/bin/sh\nexit 1"),
                home.join(".pdo/pdo.db").display()
            )
        },
        // The same delay is the restored daemon's to answer: a debug daemon
        // restarting on a loaded machine needs more than a few seconds.
        10,
    )
    .await;
    let before = daemon.status().await.unwrap();
    assert_eq!(before["install_method"], "declared", "the upgrade seam");

    let id = daemon.apply().await;
    // The daemon goes, the broken binary never answers, the executor rolls
    // back and relaunches the restored one, which reads the record.
    let after = daemon.wait_attempt(&id, "failed").await;
    let attempt = &after["last_attempt"];
    assert_eq!(attempt["rolled_back"], true, "{attempt}");
    assert_eq!(attempt["verify_timeout_secs"], 10);
    let reason = attempt["reason"].as_str().unwrap();
    assert!(
        reason.ends_with(
            "did not answer within 10 s after the restart. \
             The previous version and its data were restored."
        ),
        "{reason}"
    );
    assert_eq!(after["installed_version"], before["installed_version"]);
    let header = std::fs::read(daemon.home.path().join(".pdo/pdo.db")).unwrap();
    assert!(
        header.starts_with(b"SQLite format 3"),
        "the database is back"
    );
    assert!(
        std::fs::read(&daemon.bin).unwrap().len() > 1_000_000,
        "the real binary is back"
    );
    assert!(
        !daemon
            .marker_text()
            .contains(&format!("\"pid\":{}}}", daemon.first_pid)),
        "a new daemon"
    );
    // `pdo update log` serves the journal of the rollback.
    let log = reqwest::get(format!("{}/update/attempts/{id}/log", daemon.base))
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(log.contains("rollback"), "{log}");
    assert!(log.contains("result   failed (rolled back)"), "{log}");
    // The relaunched daemon, detached, stops with its home.
    daemon.home.assert_nothing_survives();
}

/// The same Retour automatique in Homebrew's layout: `bin/pdo` is a link to a
/// read-only file of the version's folder, and the update command installs a
/// second folder, whose binary does not start, moves the link there and drops
/// the first. The link must stay one, or Homebrew can no longer update PDO.
#[tokio::test]
async fn a_rollback_behind_homebrews_link_keeps_the_link() {
    const TARGET: &str = "../Cellar/pdo/2/bin/pdo";
    let daemon = RealDaemon::start(
        |home, bin| {
            let cellar = home.join("Cellar/pdo");
            let first = cellar.join("1/bin/pdo");
            std::fs::create_dir_all(first.parent().unwrap()).unwrap();
            std::fs::rename(bin, &first).unwrap();
            std::fs::set_permissions(&first, std::os::unix::fs::PermissionsExt::from_mode(0o555))
                .unwrap();
            std::os::unix::fs::symlink("../Cellar/pdo/1/bin/pdo", bin).unwrap();
            format!(
                "mkdir -p {cellar}/2/bin && printf '#!/bin/sh\\nexit 1\\n' > {cellar}/2/bin/pdo \
                 && chmod 555 {cellar}/2/bin/pdo && ln -sfn {TARGET} {bin} && rm -rf {cellar}/1",
                cellar = cellar.display(),
                bin = bin.display()
            )
        },
        10,
    )
    .await;
    let before = daemon.status().await.unwrap();

    let id = daemon.apply().await;
    let after = daemon.wait_attempt(&id, "failed").await;
    let attempt = &after["last_attempt"];
    assert_eq!(attempt["rolled_back"], true, "{attempt}");
    assert_eq!(after["installed_version"], before["installed_version"]);
    assert_eq!(
        std::fs::read_link(&daemon.bin).expect("bin/pdo is still a link"),
        Path::new(TARGET)
    );
    let restored = std::fs::metadata(daemon.home.path().join("Cellar/pdo/2/bin/pdo")).unwrap();
    assert!(restored.len() > 1_000_000, "the real binary is back");
    assert_eq!(
        std::os::unix::fs::PermissionsExt::mode(&restored.permissions()) & 0o777,
        0o555
    );
    // The relaunched daemon, detached, stops with its home.
    daemon.home.assert_nothing_survives();
}

/// The success path end to end, on the REAL binary: the update command puts
/// a binary that answers in another version (the real one behind a wrapper
/// that declares `9.9.9`). The attempt is `succeeded` once it answers, and the
/// snapshot is gone.
#[tokio::test]
async fn a_new_version_that_answers_succeeds_and_drops_the_snapshot() {
    let daemon = RealDaemon::start(
        |home, bin| {
            let real = home.join("pdo-real");
            std::fs::copy(bin, &real).unwrap();
            replace_binary(
                bin,
                &format!(
                    "#!/bin/sh\nPDO_UPDATE_INSTALLED_VERSION=9.9.9 exec {} \"$@\"",
                    real.display()
                ),
            )
        },
        30,
    )
    .await;
    let before = daemon.status().await.unwrap();
    assert_ne!(before["installed_version"], "9.9.9");

    let id = daemon.apply().await;
    let after = daemon.wait_attempt(&id, "succeeded").await;
    assert_eq!(
        after["installed_version"], "9.9.9",
        "the new version answers"
    );
    let attempt = &after["last_attempt"];
    assert_eq!(attempt["rolled_back"], false);
    assert_eq!(attempt["reason"], serde_json::Value::Null);
    assert!(daemon.marker_text().contains("\"version\":\"9.9.9\""));
    assert!(
        !daemon.home.path().join(".pdo/update/snapshot").exists(),
        "one snapshot, removed after a success"
    );
    // The relaunched daemon, detached, stops with its home.
    daemon.home.assert_nothing_survives();
}
