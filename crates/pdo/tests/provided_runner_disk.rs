//! The disk of a Run on a Runner an extension provides (CORE-397), through
//! the real daemon and the test extension's Runner in another process:
//!
//! - a node that leaves a *Cache de build* (`CACHEDIR.TAG`) in the clone: at
//!   the end of the Run it is gone from the Runner's clone, the Run's branch
//!   pushed; `purge_caches` purges there again and says what it did there;
//! - the node's session wraps rustc as the Runner's own `PATH` says
//!   (`RUSTC_WRAPPER`), not the daemon's;
//! - the Runner's *Santé du disque* reaches `GET /disk/health` and `pdo disk`,
//!   per Runner, the embedded one included.

use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::common::TestDaemon;
use crate::provided_runner::{
    create_run, fixture, remote_branch, runner_worktree, script, wait_for,
};
use crate::test_extension::runners::RUNNER_NAME;

const TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55\n# a build cache\n";

/// A node that leaves an ignored build cache in its worktree, and says the
/// `RUSTC_WRAPPER` its session runs with.
fn caching_script() -> String {
    format!(
        "#!/usr/bin/env bash\nset -euo pipefail\n\
         echo 'target/' >> .gitignore\n\
         mkdir -p target/debug\n\
         printf '{}' > target/CACHEDIR.TAG\n\
         head -c 4096 /dev/zero > target/debug/blob\n\
         printf 'wrapper=%s\\n' \"${{RUSTC_WRAPPER:-}}\" > \"$PDO_OUTPUT_OUT\"\n",
        TAG.replace('\n', "\\n")
    )
}

/// A directory holding an executable `sccache` that does nothing.
fn fake_sccache(dir: &Path) -> std::path::PathBuf {
    let bin = dir.join("runner-bin");
    std::fs::create_dir_all(&bin).unwrap();
    let sccache = bin.join("sccache");
    std::fs::write(&sccache, "#!/bin/sh\nexit 0\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&sccache, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

/// This process's `PATH` without any directory that holds an `sccache`.
fn path_without_sccache() -> String {
    std::env::var("PATH")
        .unwrap_or_default()
        .split(':')
        .filter(|d| !d.is_empty() && !Path::new(d).join("sccache").exists())
        .collect::<Vec<_>>()
        .join(":")
}

async fn disk_health(daemon: &TestDaemon) -> Value {
    daemon.get_json("/disk/health").await
}

/// The Runner's entry of `GET /disk/health`, once it carries `run_id`.
async fn runner_disk_with(daemon: &TestDaemon, run_id: &str) -> Value {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let health = disk_health(daemon).await;
        let runner = health["runners"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|r| r["runner"] == RUNNER_NAME)
            .cloned();
        if let Some(runner) = runner {
            let has_run = runner["runs"]
                .as_array()
                .is_some_and(|runs| runs.iter().any(|r| r["run_id"] == run_id));
            if has_run && !runner["filesystems"].as_array().unwrap().is_empty() {
                return runner;
            }
        }
        if Instant::now() > deadline {
            panic!("the Runner's disk never reached the daemon: {health:#}");
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

#[tokio::test]
async fn a_run_on_a_provided_runner_has_its_caches_purged_there_and_its_disk_reported() {
    let f = fixture([caching_script(), script("b")], |setup| {
        let bin = fake_sccache(&setup.root.with_file_name("runner-tools"));
        // The Runner's sessions find sccache on its PATH, the daemon's say
        // nothing of it: no inherited wrapper either.
        setup.env.push((
            "PDO_HARNESS_PROBE_PATH".into(),
            format!("{}:{}", bin.display(), path_without_sccache()),
        ));
        setup.env_remove.push("RUSTC_WRAPPER".into());
    })
    .await;
    let run_id = create_run(&f.daemon).await;
    let run = wait_for(
        &f.daemon,
        &run_id,
        "the Run to complete",
        Duration::from_secs(90),
        |r| r["status"] == "completed" || r["status"] == "failed",
    )
    .await;
    assert_eq!(run["status"], "completed", "{run:#}");

    // RUSTC_WRAPPER from the Runner's own PATH.
    let mirror = crate::provided_runner::worktree(&f.daemon, &run_id);
    let output =
        std::fs::read_to_string(mirror.join(".pdo/artifacts/a/iter-1/out/output.md")).unwrap();
    assert_eq!(output, "wrapper=sccache\n", "the Runner's PATH decides");

    // At the end of the Run, the cache is gone from the Runner's clone; the
    // rest of the clone stays, the branch is pushed.
    let clone = runner_worktree(&f.daemon, &run_id).await;
    let deadline = Instant::now() + Duration::from_secs(30);
    while clone.join("target").exists() {
        assert!(
            Instant::now() < deadline,
            "the cache stayed in the clone: {}",
            clone.display()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(clone.join("b.txt").exists(), "the clone stays");
    assert!(remote_branch(f.daemon.repo_root(), &run_id).is_some());

    // On demand: the purge there is said, with what it freed.
    std::fs::create_dir_all(clone.join("target")).unwrap();
    std::fs::write(clone.join("target/CACHEDIR.TAG"), TAG).unwrap();
    let resp = reqwest::Client::new()
        .post(format!("{}/runs/{run_id}/commands", f.daemon.url()))
        .json(&json!({ "kind": "purge_caches" }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let purged: Value = resp.json().await.unwrap();
    assert_eq!(purged["runner"]["runner"], RUNNER_NAME, "{purged:#}");
    assert_eq!(purged["runner"]["done"], true, "{purged:#}");
    assert_eq!(purged["runner"]["purged"].as_array().unwrap().len(), 1);
    assert!(!clone.join("target").exists());

    // The Runner's Santé du disque, per Runner, the embedded one first.
    let runner = runner_disk_with(&f.daemon, &run_id).await;
    assert_eq!(runner["embedded"], false);
    assert!(runner["age_secs"].as_u64().unwrap() < 30, "{runner:#}");
    assert!(runner["filesystems"][0]["total_bytes"].as_u64().unwrap() > 0);
    let footprint = runner["runs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["run_id"] == run_id.as_str())
        .unwrap();
    assert!(footprint["footprint_bytes"].as_u64().unwrap() > 0);
    assert_eq!(footprint["pipeline_name"], crate::provided_runner::PIPELINE);
    let health = disk_health(&f.daemon).await;
    assert_eq!(health["runners"][0]["embedded"], true, "{health:#}");
    assert_eq!(health["runners"][0]["runner"], "embedded");

    // `pdo disk` reads it per Runner.
    let url = f.daemon.url();
    let out = tokio::task::spawn_blocking(move || {
        let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_pdo"));
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("PDO_") {
                cmd.env_remove(key);
            }
        }
        cmd.arg("disk").env("PDO_DAEMON_URL", url).output().unwrap()
    })
    .await
    .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("Runner embedded (this daemon)"), "{text}");
    assert!(
        text.contains(&format!("Runner `{RUNNER_NAME}` · reported")),
        "{text}"
    );
    assert!(text.contains(&run_id), "{text}");
}
