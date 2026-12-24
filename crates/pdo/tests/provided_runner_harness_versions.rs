//! The versions of the harnesses a provided Runner carries, as an extension
//! reads them through `Host::harness_versions` (`GET
//! /ext/test/harness-versions`): declared by the real `pdo runner` at the
//! opening of its link, declared again when a harness changes on its machine
//! without restarting it, absent for a Runner of an earlier revision.

use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::provided_runner::{create_run, fixture_of, wait_node, Fixture, AGENT_YAML};
use crate::provided_runner_tentative::TAIL;
use crate::test_extension::runners::{RunnerSetup, RUNNER};

/// Write the fake harness `name` into `dir`, answering `version`.
fn harness(dir: &Path, name: &str, version: &str) {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join(name);
    // Written beside, then moved: a probe never runs a half-written script.
    let next = dir.join(format!(".{name}.next"));
    std::fs::write(
        &next,
        format!("#!/bin/sh\n[ \"$1\" = --version ] && printf '%s\\n' '{version}'\n"),
    )
    .unwrap();
    std::fs::set_permissions(&next, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::rename(next, path).unwrap();
}

async fn fixture(harnesses: &Path, tweak: impl FnOnce(&mut RunnerSetup)) -> Fixture {
    let path = harnesses.to_string_lossy().into_owned();
    fixture_of(AGENT_YAML, vec![("w", "do it".to_string())], |setup| {
        setup.tmux_cmd = Some(TAIL.to_string());
        setup.env.push(("PDO_HARNESS_PROBE_PATH".to_string(), path));
        setup
            .args
            .extend(["--harness-probe-ms".to_string(), "300".to_string()]);
        tweak(setup);
    })
    .await
}

async fn versions(f: &Fixture) -> Value {
    f.daemon.get_json("/ext/test/harness-versions").await
}

/// Until the Runner declared `claude` at `version`.
async fn until_declared(f: &Fixture, version: &str) -> Value {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let read = versions(f).await;
        if read["runners"][RUNNER]["claude"] == version {
            return read;
        }
        assert!(
            Instant::now() < deadline,
            "never declared {version}: {read}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test]
async fn a_runner_declares_its_harnesses_then_a_new_version_without_restarting() {
    let dir = tempfile::tempdir().unwrap();
    harness(dir.path(), "claude", "2.1.355 (Claude Code)");
    harness(dir.path(), "pi", "0.85.1");
    let f = fixture(dir.path(), |_| {}).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;

    let read = until_declared(&f, "2.1.355 (Claude Code)").await;
    assert_eq!(read["runners"][RUNNER]["pi"], "0.85.1", "{read}");
    assert!(
        read["runners"][RUNNER].get("copilot").is_none(),
        "a harness not installed there is absent: {read}"
    );
    assert!(read["host"].is_object(), "the daemon's machine's: {read}");

    // Updated on its machine, its process untouched.
    harness(dir.path(), "claude", "2.1.356 (Claude Code)");
    let read = until_declared(&f, "2.1.356 (Claude Code)").await;
    assert_eq!(read["runners"][RUNNER]["pi"], "0.85.1", "{read}");
}

#[tokio::test]
async fn a_runner_of_an_earlier_revision_declares_no_version_and_nothing_fails() {
    let dir = tempfile::tempdir().unwrap();
    harness(dir.path(), "claude", "2.1.355 (Claude Code)");
    let f = fixture(dir.path(), |setup| setup.says_revision = Some(9)).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    // Several probes later, still nothing declared.
    tokio::time::sleep(Duration::from_millis(1_500)).await;
    let read = versions(&f).await;
    assert!(read["runners"].get(RUNNER).is_none(), "{read}");
}
