//! CORE-455 against the real daemon: an Extension installée uses the Hôte as
//! a compiled one does, its command line and its skills work, and two
//! extensions call each other by name whatever their mode.
//!
//! The seam is the internal test extension and its interop peers, each played
//! compiled (`main_with`) and installed (`examples/test_extension.rs`,
//! `examples/peer_extension.rs`). What a person observes of the Host side is
//! the same function of the daemon, asserted once and equal on both.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::cli_operator::pdo_in;
use crate::common::flow::seed_solo;
use crate::common::TestDaemon;
use crate::test_extension::interop::Peer;
use crate::test_extension::{Refusal, TestExtension};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Compiled,
    Installed,
}

const MODES: [Mode; 2] = [Mode::Compiled, Mode::Installed];

fn example(name: &str) -> PathBuf {
    let profile = Path::new(env!("CARGO_BIN_EXE_pdo")).parent().unwrap();
    let path = profile.join("examples").join(name);
    if !path.exists() {
        let status = std::process::Command::new(env!("CARGO"))
            .args(["build", "-p", "pdo-daemon", "--example", name])
            .status()
            .expect("cargo builds the example");
        assert!(status.success(), "cargo build --example {name}");
    }
    path
}

/// A folder holding the executable `extension`: the example `name`, run with
/// `env`.
fn stage(into: &Path, folder: &str, name: &str, env: &[(&str, &str)]) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let folder = into.join(folder);
    std::fs::create_dir_all(&folder).unwrap();
    let target = folder.join("extension");
    let exports: String = env
        .iter()
        .map(|(k, v)| format!("export {k}='{v}'\n"))
        .collect();
    std::fs::write(
        &target,
        format!("#!/bin/sh\n{exports}exec '{}'\n", example(name).display()),
    )
    .unwrap();
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)).unwrap();
    folder
}

async fn install(daemon: &TestDaemon, folder: &Path) {
    let response = reqwest::Client::new()
        .post(format!("{}/installed-extensions", daemon.url()))
        .json(&json!({ "path": folder }))
        .send()
        .await
        .unwrap();
    let status = response.status().as_u16();
    let body = response.text().await.unwrap();
    assert_eq!(status, 201, "{body}");
}

async fn remove(daemon: &TestDaemon, id: &str) {
    let status = reqwest::Client::new()
        .delete(format!(
            "{}/installed-extensions/{id}?confirmed=true",
            daemon.url()
        ))
        .send()
        .await
        .unwrap()
        .status()
        .as_u16();
    assert_eq!(status, 204);
}

/// A daemon with the `solo` pipeline and the test extension in `mode`.
async fn daemon_with_test_extension(mode: Mode, area: &Path) -> TestDaemon {
    let compiled = match mode {
        Mode::Compiled => TestExtension::new(Refusal::Nothing).0.boxed(),
        Mode::Installed => vec![],
    };
    let daemon = TestDaemon::spawn_configured(
        |repo| seed_solo(repo, &[("solo", false)]),
        move |root, config| {
            config.sandbox_home_override = Some(root.join("home"));
            pdo::compose(config, compiled, None).unwrap();
        },
    )
    .await
    .unwrap();
    if mode == Mode::Installed {
        install(&daemon, &stage(area, "test", "test_extension", &[])).await;
    }
    daemon
}

async fn cli(daemon: &TestDaemon, args: &[&str]) -> Value {
    let out = pdo_in(&daemon.url(), daemon.home().as_path(), args).await;
    json!({ "code": out.code, "stdout": out.stdout, "stderr": out.stderr })
}

async fn post(daemon: &TestDaemon, path: &str, body: Value) -> (u16, Value) {
    let response = reqwest::Client::new()
        .post(format!("{}{path}", daemon.url()))
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = response.status().as_u16();
    (status, response.json().await.unwrap_or(Value::Null))
}

/// What the Host side of the test extension answers: a Run created through
/// it, the reads of the Host, its command line, its skill.
async fn observe_host(daemon: &TestDaemon) -> Value {
    // `Host::create_run`: the Run exists and is the caller's.
    let (status, created) = post(
        daemon,
        "/ext/test/runs",
        json!({ "pipeline": "solo", "input": "go", "repo": daemon.target_repo(), "name": "From the host" }),
    )
    .await;
    assert_eq!(status, 201, "{created}");
    let run_id = created["run_id"].as_str().unwrap().to_string();
    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    // A refusal of the core comes back as `POST /runs` answers it.
    let (refused_status, refused) = post(
        daemon,
        "/ext/test/runs",
        json!({ "pipeline": "no-such-pipeline", "input": "go", "repo": daemon.target_repo() }),
    )
    .await;
    // `Host::run_names`, `Host::public_url`, `Host::run_merge_state`.
    let names = cli(daemon, &["ext", "test", "names", &run_id]).await;
    let public_url = cli(daemon, &["ext", "test", "public-url"]).await;
    let merge = cli(daemon, &["ext", "test", "merge", &run_id]).await;
    let unknown_names = cli(daemon, &["ext", "test", "names", "no-such-run"]).await;
    // `Host::run_events`, through the history of the Runs.
    let events = cli(daemon, &["ext", "test", "history", "events", &run_id]).await;
    let events_json: Value = serde_json::from_str(events["stdout"].as_str().unwrap()).unwrap();
    let kinds: Vec<Value> = events_json
        .as_array()
        .map(|all| all.iter().map(|e| e["kind"].clone()).take(1).collect())
        .unwrap_or_default();
    // `pdo ext <id> …`: its output, its stderr, its exit code.
    let echo = cli(daemon, &["ext", "test", "echo", "hello", "world"]).await;
    let exit = cli(daemon, &["ext", "test", "exit", "7"]).await;
    let unknown = cli(daemon, &["ext", "test", "nonsense"]).await;
    let listed = cli(daemon, &["ext"]).await;
    json!({
        "run": { "created_by": run["created_by"], "name": run["name"] },
        "refused": [refused_status, refused],
        "names": names,
        "unknown_names": unknown_names,
        "public_url_ok": public_url["code"],
        "merge_ok": merge["code"],
        "first_event": kinds,
        "echo": echo,
        "exit": exit,
        "unknown": unknown,
        "listed": listed["stdout"].as_str().unwrap().contains("test"),
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn the_host_side_of_the_test_extension_answers_the_same_compiled_and_installed() {
    let area = tempfile::tempdir().unwrap();
    let mut views = vec![];
    for mode in MODES {
        let daemon = daemon_with_test_extension(mode, area.path()).await;
        let view = observe_host(&daemon).await;
        // What the Hôte did for it, spelled out once for both modes.
        assert_eq!(
            view["run"]["created_by"],
            json!({ "kind": "local_operator" })
        );
        assert_eq!(view["run"]["name"], "From the host");
        assert_ne!(view["refused"][0], 201, "{view}");
        assert_eq!(view["echo"]["code"], 0, "{mode:?}: {view}");
        assert_eq!(view["echo"]["stdout"], "hello world\n");
        assert!(view["echo"]["stderr"].as_str().unwrap().contains("actor:"));
        assert_eq!(view["exit"]["code"], 7);
        assert_eq!(view["unknown"]["code"], 2);
        assert_eq!(view["listed"], true);
        assert_eq!(view["public_url_ok"], 0);
        assert_eq!(view["merge_ok"], 0);
        views.push(view);
    }
    assert_eq!(views[0], views[1], "compiled and installed differ");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_cli_help_lists_an_installed_extension_and_its_exit_code_comes_back() {
    let area = tempfile::tempdir().unwrap();
    let daemon = daemon_with_test_extension(Mode::Installed, area.path()).await;
    let index = daemon.get_json("/ext").await;
    assert_eq!(
        index[0]["cli"]["summary"],
        "Echo, cat, exit with a code: the test of `pdo ext`"
    );
    let out = pdo_in(&daemon.url(), daemon.home().as_path(), &["ext"]).await;
    assert!(out.stdout.contains("test"), "{}", out.stdout);
    let cat = {
        use std::io::Write;
        let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_pdo"))
            .args(["ext", "test", "cat"])
            .env("PDO_DAEMON_URL", daemon.url())
            .env_remove("PDO_RUN_ID")
            .env_remove("PDO_NODE_ID")
            .env_remove("PDO_TOKEN")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"bytes \xff in")
            .unwrap();
        tokio::task::spawn_blocking(move || child.wait_with_output().unwrap())
            .await
            .unwrap()
    };
    assert_eq!(cat.stdout, b"bytes \xff in");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_skills_of_an_installed_extension_are_in_the_bank_and_leave_with_it() {
    let area = tempfile::tempdir().unwrap();
    let names = |daemon: &TestDaemon| {
        let daemon_url = daemon.url();
        async move {
            let skills: Value = reqwest::get(format!("{daemon_url}/settings/skills"))
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            skills
                .as_array()
                .cloned()
                .or_else(|| skills["skills"].as_array().cloned())
                .unwrap_or_default()
                .iter()
                .filter_map(|s| s["id"].as_str().map(str::to_string))
                .collect::<Vec<_>>()
        }
    };
    let compiled = daemon_with_test_extension(Mode::Compiled, area.path()).await;
    let compiled_skills = names(&compiled).await;
    let compiled_skill = compiled_skills
        .iter()
        .find(|id| id.contains("test-extension-cli"))
        .cloned()
        .expect("a compiled extension's skill is in the bank");

    let installed = daemon_with_test_extension(Mode::Installed, area.path()).await;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !names(&installed).await.contains(&compiled_skill) {
        assert!(std::time::Instant::now() < deadline, "the skill never came");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    remove(&installed, "test").await;
    assert!(
        !names(&installed).await.contains(&compiled_skill),
        "it disappears when the extension is removed"
    );
}

// ---- the Appel entre Extensions -------------------------------------------

/// A daemon with peers `a` and `b`, each in its own mode.
async fn daemon_with_peers(a: Mode, b: Mode, area: &Path) -> TestDaemon {
    let mut compiled: Vec<Box<dyn pdo::extension_api::Extension>> = vec![];
    for (id, mode) in [("a", a), ("b", b)] {
        if mode == Mode::Compiled {
            compiled.push(Box::new(Peer::new(id).0));
        }
    }
    let daemon = TestDaemon::spawn_with_extensions(|_| Ok(()), compiled)
        .await
        .unwrap();
    for (id, mode) in [("a", a), ("b", b)] {
        if mode == Mode::Installed {
            let folder = stage(area, id, "peer_extension", &[("PDO_TEST_PEER", id)]);
            install(&daemon, &folder).await;
        }
    }
    daemon
}

async fn call(daemon: &TestDaemon, from: &str, callee: &str, name: &str) -> (u16, Value) {
    post(
        daemon,
        &format!("/ext/{from}/call"),
        json!({ "callee": callee, "name": name, "payload": { "n": 1 } }),
    )
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_named_call_works_in_the_four_combinations_of_compiled_and_installed() {
    let area = tempfile::tempdir().unwrap();
    for a in MODES {
        for b in MODES {
            let daemon = daemon_with_peers(a, b, area.path()).await;
            let label = format!("{a:?} -> {b:?}");

            let (status, answer) = call(&daemon, "a", "b", "who").await;
            assert_eq!(status, 200, "{label}: {answer}");
            // The callee learns who calls: the core names it.
            assert_eq!(
                answer["answer"],
                json!({ "me": "b", "caller": "a", "actor": "local_operator", "payload": { "n": 1 } }),
                "{label}"
            );

            // The other way round, the caller is the other id.
            let (_, back) = call(&daemon, "b", "a", "who").await;
            assert_eq!(back["answer"]["caller"], "b", "{label}");

            // A refusal of the callee's own is typed.
            let (status, refused) = call(&daemon, "a", "b", "refuse").await;
            assert_eq!(status, 409, "{label}");
            assert_eq!(refused["refused"]["reason"], "not_today", "{label}");

            // A name it does not know.
            let (status, refused) = call(&daemon, "a", "b", "no-such-call").await;
            assert_eq!(status, 404, "{label}");
            assert_eq!(refused["refused"]["reason"], "unknown_call", "{label}");

            // A callee that panics.
            let (status, refused) = call(&daemon, "a", "b", "boom").await;
            assert_eq!(status, 502, "{label}");
            assert_eq!(refused["refused"]["reason"], "call_failed", "{label}");

            // An absent callee.
            let (status, refused) = call(&daemon, "a", "ghost", "who").await;
            assert_eq!(status, 404, "{label}");
            assert_eq!(refused["refused"]["reason"], "extension_absent", "{label}");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_call_to_an_extension_being_removed_fails_cleanly() {
    let area = tempfile::tempdir().unwrap();
    let daemon = daemon_with_peers(Mode::Compiled, Mode::Installed, area.path()).await;
    remove(&daemon, "b").await;
    let (status, refused) = call(&daemon, "a", "b", "who").await;
    assert_eq!(status, 404, "{refused}");
    assert_eq!(refused["refused"]["reason"], "extension_absent");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_installed_extension_whose_daemon_is_gone_fails_its_host_calls_cleanly() {
    let area = tempfile::tempdir().unwrap();
    let daemon = daemon_with_peers(Mode::Installed, Mode::Compiled, area.path()).await;
    remove(&daemon, "a").await;
    // `a` is gone: its secret no longer names anyone, and the route is too.
    let (status, _) = call(&daemon, "a", "b", "who").await;
    assert_eq!(status, 404);
}
