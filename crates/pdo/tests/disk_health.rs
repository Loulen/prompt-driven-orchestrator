//! Layer 3a — the Santé du disque (CORE-396) through the real daemon:
//! `GET /disk/health` routed by the composition root, the footprints filled by
//! the background measure (driven here through its test seam), and `pdo disk`
//! through the real binary.

use std::process::Command;
use std::time::Duration;

use crate::common::TestDaemon;

const CACHEDIR_SIGNATURE: &str = "Signature: 8a477f597d28d172789f06886806bc55";

fn seed(_: &std::path::Path) -> anyhow::Result<()> {
    Ok(())
}

async fn get_disk_health(daemon: &TestDaemon) -> serde_json::Value {
    let resp = reqwest::Client::new()
        .get(format!("{}/disk/health", daemon.url()))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    resp.json().await.unwrap()
}

/// A Run's directory in `repo`: 1000 bytes of source and a tagged `target/`.
fn run_dir(repo: &std::path::Path, run_id: &str) {
    let worktree = repo.join(".pdo/runs").join(run_id).join("worktree");
    std::fs::create_dir_all(worktree.join("target/debug")).unwrap();
    std::fs::write(worktree.join("lib.rs"), vec![b'x'; 1_000]).unwrap();
    std::fs::write(worktree.join("target/CACHEDIR.TAG"), CACHEDIR_SIGNATURE).unwrap();
    std::fs::write(worktree.join("target/debug/blob"), vec![b'x'; 4_000]).unwrap();
}

async fn pdo(daemon: &TestDaemon, args: &[&str]) -> (Option<i32>, String) {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let url = daemon.url();
    let output = tokio::task::spawn_blocking(move || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_pdo"));
        cmd.args(&args);
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("PDO_") {
                cmd.env_remove(key);
            }
        }
        cmd.env("PDO_DAEMON_URL", &url).output().unwrap()
    })
    .await
    .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "pdo {stderr}");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    )
}

#[tokio::test]
async fn the_route_lists_each_live_run_footprint_after_a_measure() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let repo = tempfile::tempdir().unwrap();
    let repo_path = repo.path().to_string_lossy().into_owned();
    daemon.seed_run_in("r-disk", "relay", &repo_path).await;
    run_dir(repo.path(), "r-disk");

    daemon.measure_disk_tick().await;
    let health = get_disk_health(&daemon).await;
    assert!(health["measured_at"].is_string(), "{health}");
    assert!(["ok", "warn", "critical"].contains(&health["level"].as_str().unwrap()));
    assert!(health["thresholds"]["warn_pct"].is_u64());
    assert!(
        !health["filesystems"].as_array().unwrap().is_empty(),
        "{health}"
    );
    let run = health["runs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["run_id"] == "r-disk")
        .unwrap_or_else(|| panic!("the live Run is listed: {health}"));
    assert_eq!(run["status"], "running");
    assert_eq!(run["pipeline_name"], "relay");
    assert_eq!(run["effective_repo"], repo_path.as_str());
    let cache = (CACHEDIR_SIGNATURE.len() + 4_000) as u64;
    assert_eq!(run["build_cache_bytes"].as_u64(), Some(cache));
    assert_eq!(run["footprint_bytes"].as_u64(), Some(cache + 1_000));

    // `pdo disk --json` is the route's JSON; the text names the mount and the Run.
    let (_, json) = pdo(&daemon, &["disk", "--json"]).await;
    let cli: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(cli["runs"], health["runs"]);
    assert_eq!(cli["level"], health["level"]);
    let (code, text) = pdo(&daemon, &["disk"]).await;
    assert_eq!(code, Some(0));
    let mount = health["filesystems"][0]["mount"].as_str().unwrap();
    assert!(text.starts_with(mount), "{text}");
    assert!(text.contains("r-disk  relay"), "{text}");
}

#[tokio::test]
async fn the_daemon_measures_at_boot_and_a_nested_one_never() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let health = get_disk_health(&daemon).await;
        if health["measured_at"].is_string() {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the boot measure never ran: {health}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    let nested = TestDaemon::spawn_nested(seed).await.unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    let health = get_disk_health(&nested).await;
    assert!(health["measured_at"].is_null(), "{health}");
    assert_eq!(health["runs"], serde_json::json!([]));
}
