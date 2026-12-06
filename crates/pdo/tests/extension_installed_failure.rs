//! CORE-454: an installed extension that fails never takes PDO with it. Its
//! process is killed, crashes in a loop, hangs, or is replaced by something
//! that never answers: the hooks give their neutral answer (`authorize`
//! refuses), the daemon restarts the process with a growing delay and shows its
//! state, and everything else of PDO keeps working.
//!
//! The hooks that work, and the same assertions on a compiled extension, are in
//! `extension_hooks_installed.rs`.

use std::path::Path;
use std::time::{Duration, Instant};

use reqwest::StatusCode;
use serde_json::{json, Value};

use crate::cli_operator::pdo_in;
use crate::common::TestDaemon;
use crate::extension_installed::{extensions, get, install, real_daemon, stage, staging_area};

async fn daemon_with_installed(
    example_name: &str,
    env: &[(&str, &str)],
) -> (TestDaemon, tempfile::TempDir) {
    let daemon = TestDaemon::spawn_with_extensions(|_| Ok(()), vec![])
        .await
        .unwrap();
    let area = staging_area();
    let folder = stage(area.path(), "ext", example_name, env);
    let (status, body) = install(&daemon, &folder).await;
    assert_eq!(status, 201, "{body}");
    (daemon, area)
}

async fn create_project(daemon: &TestDaemon, name: &str) -> (StatusCode, Value) {
    let response = reqwest::Client::new()
        .post(format!("{}/projects", daemon.url()))
        .json(&json!({ "name": name }))
        .send()
        .await
        .unwrap();
    let status = response.status();
    (status, response.json().await.unwrap_or(Value::Null))
}

async fn state_of(daemon: &TestDaemon) -> Value {
    extensions(daemon).await[0].clone()
}

fn kill(pid: u64) {
    // SAFETY: a signal to the extension process this test started.
    unsafe { libc::kill(pid as i32, libc::SIGKILL) };
}

// ---- the FP: killed, refused meanwhile, back -----------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn a_killed_extension_is_restarted_and_refuses_what_it_vetoes_meanwhile() {
    let (daemon, _area) = daemon_with_installed("test_extension", &[]).await;
    // It refuses one precise Operation, with its reason.
    let refuse = reqwest::Client::new()
        .post(format!("{}/ext/test/refusal", daemon.url()))
        .json(&json!({ "refuse": "project:create" }))
        .send()
        .await
        .unwrap();
    assert_eq!(refuse.status(), 200);
    let (status, refused) = create_project(&daemon, "Nope").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    // Another Operation goes through.
    let other = reqwest::Client::new()
        .post(format!("{}/settings/agent-profiles", daemon.url()))
        .json(&json!({ "name": "Fast", "harness": "claude" }))
        .send()
        .await
        .unwrap();
    assert_eq!(other.status(), 201);

    let before = state_of(&daemon).await["pid"].as_u64().unwrap();
    kill(before);

    // It shows restarting, with the crash and the exit.
    let deadline = Instant::now() + Duration::from_secs(10);
    let restarting = loop {
        let view = state_of(&daemon).await;
        if view["state"] == "restarting" {
            break view;
        }
        assert!(Instant::now() < deadline, "never restarting: {view}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert_eq!(restarting["restart"]["attempt"], 1, "{restarting}");
    assert!(
        restarting["detail"].as_str().unwrap().contains("signal"),
        "{restarting}"
    );

    // Meanwhile: the Operation it refuses is still refused (it is down, and a
    // down extension refuses), PDO stays usable, its routes say so.
    let (status, refused) = create_project(&daemon, "Still no").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert!(
        refused["reason"].as_str().unwrap().contains("unavailable"),
        "{refused}"
    );
    assert_eq!(get(&daemon, "/sessions").await.0, 200);
    let (status, body) = get(&daemon, "/ext/test").await;
    assert_eq!(status, 502, "{body}");

    // It is back, in a new process, answering again.
    let deadline = Instant::now() + Duration::from_secs(20);
    let back = loop {
        let view = state_of(&daemon).await;
        if view["state"] == "running" {
            break view;
        }
        assert!(Instant::now() < deadline, "never running again: {view}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_ne!(back["pid"].as_u64().unwrap(), before);
    let (status, created) = create_project(&daemon, "Welcome back").await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
}

// ---- only the declared hooks are sent -----------------------------------------

async fn calls(daemon: &TestDaemon) -> Vec<String> {
    let (status, body) = get(daemon, "/ext/fake/calls").await;
    assert_eq!(status, 200, "{body}");
    serde_json::from_str(&body).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hook_the_extension_did_not_declare_is_never_sent_to_it() {
    let (daemon, _area) =
        daemon_with_installed("fake_extension", &[("FAKE_HOOKS", "on_event")]).await;
    assert_eq!(create_project(&daemon, "One").await.0, StatusCode::CREATED);
    let seen = loop_until("an event", || async {
        let seen = calls(&daemon).await;
        seen.iter()
            .any(|c| c.starts_with("on_event"))
            .then_some(seen)
    })
    .await;
    assert!(
        seen.iter().all(|c| c.starts_with("on_event")),
        "only on_event was declared, only on_event was sent: {seen:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_extension_that_declares_nothing_is_sent_every_hook() {
    let (daemon, _area) = daemon_with_installed("fake_extension", &[]).await;
    assert_eq!(create_project(&daemon, "One").await.0, StatusCode::CREATED);
    let seen = calls(&daemon).await;
    for hook in ["authorize project", "identify", "on_create project"] {
        assert!(seen.iter().any(|c| c == hook), "{hook} in {seen:?}");
    }
}

async fn loop_until<T, F: std::future::Future<Output = Option<T>>>(
    what: &str,
    mut check: impl FnMut() -> F,
) -> T {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(found) = check().await {
            return found;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

// ---- a hang: one deadline, then nothing, and the daemon stays responsive --------

#[tokio::test(flavor = "multi_thread")]
async fn an_extension_that_hangs_costs_one_deadline_and_the_daemon_stays_responsive() {
    let (daemon, _area) = daemon_with_installed(
        "fake_extension",
        &[("FAKE_HOOKS", "authorize"), ("FAKE_HANG_MS", "30000")],
    )
    .await;
    let url = daemon.url();

    // The Operation waits for the extension's deadline (1 s), then is refused.
    let stuck = {
        let daemon_url = url.clone();
        tokio::spawn(async move {
            let started = Instant::now();
            let response = reqwest::Client::new()
                .post(format!("{daemon_url}/projects"))
                .json(&json!({ "name": "Stuck" }))
                .send()
                .await
                .unwrap();
            (response.status(), started.elapsed())
        })
    };
    // Meanwhile the daemon answers what does not wait for the extension.
    tokio::time::sleep(Duration::from_millis(100)).await;
    for _ in 0..10 {
        let started = Instant::now();
        let response = reqwest::get(format!("{url}/sessions")).await.unwrap();
        assert_eq!(response.status(), 200);
        assert!(
            started.elapsed() < Duration::from_millis(500),
            "the daemon answers while an extension hangs: {:?}",
            started.elapsed()
        );
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    let (status, took) = stuck.await.unwrap();
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(
        took >= Duration::from_millis(900) && took < Duration::from_secs(5),
        "one deadline: {took:?}"
    );

    // Then the extension is not asked again for a moment: no more waiting.
    let started = Instant::now();
    let (status, refused) = create_project(&daemon, "Next").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert!(
        started.elapsed() < Duration::from_millis(500),
        "{:?}",
        started.elapsed()
    );
}

// ---- a crash loop stops ----------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn an_extension_that_keeps_crashing_stops_after_five_crashes_and_says_so() {
    let area = staging_area();
    let folder = stage(
        area.path(),
        "ext",
        "fake_extension",
        &[("FAKE_EXIT_MS", "50")],
    );
    let home = tempfile::tempdir().unwrap();
    // A short base delay: the default (1 s, doubling) would take 15 s to give up.
    let (mut daemon, url) =
        real_daemon(home.path(), &[("PDO_EXTENSION_RESTART_BASE_MS", "40")]).await;
    let installed = pdo_in(
        &url,
        home.path(),
        &[
            "ext",
            "install",
            "--file",
            folder.to_str().unwrap(),
            "--json",
        ],
    )
    .await;
    installed.ok();

    let stopped = loop_until_view(&url, "the extension to stop", |view| {
        view["state"] == "failed"
    })
    .await;
    assert_eq!(
        stopped["restart"],
        json!({ "attempt": 5, "max": 5 }),
        "{stopped}"
    );
    assert!(
        stopped["detail"].as_str().unwrap().contains("exited"),
        "{stopped}"
    );

    // The CLI says it too, and the routes answer « unavailable ».
    let list = pdo_in(&url, home.path(), &["ext", "list"]).await;
    let text = list.ok();
    assert!(text.contains("failed (stopped after 5 crashes)"), "{text}");
    let response = reqwest::get(format!("{url}/ext/fake/whoami"))
        .await
        .unwrap();
    assert_eq!(response.status(), 502);

    // Restart gives it five more.
    let restart = reqwest::Client::new()
        .post(format!("{url}/installed-extensions/fake/restart"))
        .send()
        .await
        .unwrap();
    let status = restart.status();
    assert!(
        status.is_success(),
        "{status}: {}",
        restart.text().await.unwrap_or_default()
    );
    let again = loop_until_view(&url, "the count to start over", |view| {
        view["state"] == "restarting" && view["restart"]["attempt"] == 1
    })
    .await;
    assert_eq!(again["restart"]["max"], 5);

    let _ = daemon.kill();
    let _ = daemon.wait();
}

async fn loop_until_view(url: &str, what: &str, holds: impl Fn(&Value) -> bool) -> Value {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let view: Value = reqwest::get(format!("{url}/installed-extensions"))
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        if let Some(first) = view.get(0).filter(|v| holds(v)) {
            return first.clone();
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {what}: {view}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

// ---- a daemon that restarts does not open a gap --------------------------------

/// The executable the daemon kept for the installed extension, under `home`.
fn kept_executable(home: &Path) -> std::path::PathBuf {
    fn walk(dir: &Path) -> Option<std::path::PathBuf> {
        for entry in std::fs::read_dir(dir).ok()?.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if let Some(found) = walk(&path) {
                    return Some(found);
                }
            } else if path.file_name().is_some_and(|n| n == "extension") {
                return Some(path);
            }
        }
        None
    }
    walk(&home.join(".pdo/extension-bin")).expect("the daemon kept the executable")
}

#[tokio::test(flavor = "multi_thread")]
async fn after_a_restart_of_the_daemon_an_extension_that_does_not_start_still_refuses() {
    use std::os::unix::fs::PermissionsExt;
    let area = staging_area();
    let folder = stage(area.path(), "ext", "test_extension", &[]);
    let home = tempfile::tempdir().unwrap();
    let (mut first, url) = real_daemon(home.path(), &[]).await;
    let installed = pdo_in(
        &url,
        home.path(),
        &[
            "ext",
            "install",
            "--file",
            folder.to_str().unwrap(),
            "--json",
        ],
    )
    .await;
    installed.ok();
    let _ = first.kill();
    let _ = first.wait();

    // The extension can no longer start: its executable never answers.
    let executable = kept_executable(home.path());
    // Replaced by rename: the killed daemon's extension may still be running
    // the old file, which a write would refuse ("text file busy").
    let replacement = executable.with_extension("new");
    std::fs::write(&replacement, "#!/bin/sh\nexec sleep 600\n").unwrap();
    std::fs::set_permissions(&replacement, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::rename(&replacement, &executable).unwrap();

    let (mut second, url) = real_daemon(home.path(), &[]).await;
    // Registered from what it declared when it was installed, and down: its
    // `authorize` refuses, so the restart opened no gap in what it vetoes.
    let response = reqwest::Client::new()
        .post(format!("{url}/projects"))
        .json(&json!({ "name": "Nope" }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let refused: Value = response.json().await.unwrap();
    assert!(
        refused["reason"].as_str().unwrap().contains("unavailable"),
        "{refused}"
    );
    let _ = second.kill();
    let _ = second.wait();
}
