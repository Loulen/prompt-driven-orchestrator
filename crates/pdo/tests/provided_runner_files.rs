//! A node on a Runner an extension provides, whose disk the daemon does not
//! share, reaching the daemon with its files:
//!
//! - its live artifacts (`live/`) are relayed while it runs: `GET
//!   /runs/{id}/nodes/{node}/io` lists them with an `updated_at`, and follows
//!   a rewrite by rename;
//! - `pdo page mount` sends the page's folder: the daemon serves its own copy
//!   under `/pages/<name>/`, still once the node removed its folder;
//! - `pdo ext <id>` sends the files its arguments name: the extension reads
//!   them on the daemon's side;
//! - past the limit, both say so and nothing is sent.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::common::TestDaemon;
use crate::provided_runner::fixture;
use crate::provided_runner::{create_run, fixture_of, script, wait_for, wait_node, worktree};

/// `start → a → b → end`, `a` publishing a live `status`.
const LIVE_YAML: &str = r#"name: two-on-runner
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: a
    name: a
    type: script
    outputs:
      - name: out
    live_artifacts:
      - name: status
  - id: b
    name: b
    type: script
    outputs:
      - name: out
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: a, port: in }
  - source: { node: a, port: out }
    target: { node: b, port: in }
  - source: { node: b, port: out }
    target: { node: end, port: result }
"#;

/// Wait for `file` to exist (the test's signal), at most a minute.
fn wait_for_file(file: &Path) -> String {
    format!(
        "for _ in $(seq 600); do [ -e '{}' ] && break; sleep 0.1; done\n",
        file.display()
    )
}

/// The live artifact `status` of node `a`, as the daemon lists it.
async fn status_of(daemon: &TestDaemon, run_id: &str) -> Value {
    let io = daemon
        .get_json(&format!("/runs/{run_id}/nodes/a/io?iter=1"))
        .await;
    io["live"]
        .as_array()
        .and_then(|live| live.iter().find(|l| l["name"] == "status").cloned())
        .unwrap_or_else(|| panic!("no live `status` in {io:#}"))
}

/// Until the daemon's copy of `a`'s `status.md` reads `text`.
async fn wait_status(daemon: &TestDaemon, run_id: &str, text: &str) -> Value {
    let copy = worktree(daemon, run_id).join(".pdo/artifacts/a/iter-1/live/status.md");
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let status = status_of(daemon, run_id).await;
        let read = std::fs::read_to_string(&copy).unwrap_or_default();
        if read == text && status["updated_at"].is_string() {
            return status;
        }
        if Instant::now() > deadline {
            panic!("the daemon never read `{text:?}` (it reads {read:?}): {status:#}");
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test]
async fn the_live_artifacts_of_a_node_on_a_runner_reach_the_daemon_while_it_runs() {
    let signals = tempfile::tempdir().unwrap();
    let (go, done) = (signals.path().join("go"), signals.path().join("done"));
    let a = format!(
        "#!/usr/bin/env bash\nset -euo pipefail\n\
         mkdir -p \"$PDO_LIVE_DIR\"\n\
         printf 'step 1\\n' > \"$PDO_LIVE_DIR/status.md\"\n\
         {}\
         printf 'step 2\\n' > \"$PDO_LIVE_DIR/status.md.tmp\"\n\
         mv \"$PDO_LIVE_DIR/status.md.tmp\" \"$PDO_LIVE_DIR/status.md\"\n\
         {}\
         printf 'done\\n' > \"$PDO_OUTPUT_OUT\"\n",
        wait_for_file(&go),
        wait_for_file(&done),
    );
    let f = fixture_of(LIVE_YAML, vec![("a", a), ("b", script("b"))], |_| {}).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "a", "running").await;

    let first = wait_status(&f.daemon, &run_id, "step 1\n").await;
    assert_eq!(
        first["files"].as_array().map(Vec::len),
        Some(1),
        "{first:#}"
    );

    std::fs::write(&go, "").unwrap();
    let second = wait_status(&f.daemon, &run_id, "step 2\n").await;
    assert!(second["updated_at"].is_string(), "{second:#}");
    let live = worktree(&f.daemon, &run_id).join(".pdo/artifacts/a/iter-1/live");
    let names: Vec<String> = std::fs::read_dir(&live)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["status.md"], "no file half-written or aside");

    std::fs::write(&done, "").unwrap();
    let run = wait_for(
        &f.daemon,
        &run_id,
        "the Run to end",
        Duration::from_secs(60),
        |r| r["status"] == "completed" || r["status"] == "failed",
    )
    .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    assert_eq!(
        status_of(&f.daemon, &run_id).await["files"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
}

/// The output of node `a`.
fn output_of(daemon: &TestDaemon, run_id: &str) -> String {
    std::fs::read_to_string(worktree(daemon, run_id).join(".pdo/artifacts/a/iter-1/out/output.md"))
        .unwrap_or_default()
}

#[tokio::test]
async fn a_node_on_a_runner_mounts_a_page_and_hands_a_file_to_an_extension() {
    let a = "#!/usr/bin/env bash\nset -u\n\
             mkdir -p proto/img\n\
             printf '<h1>proto</h1>' > proto/index.html\n\
             printf 'png' > proto/img/a.png\n\
             pdo page mount proto proto > mount.out 2>&1; echo \"mount=$?\" >> codes\n\
             rm -rf proto\n\
             printf 'attached' > shot.txt\n\
             pdo ext test read shot.txt > read.out 2>&1; echo \"read=$?\" >> codes\n\
             pdo ext test read \"$PWD/shot.txt\" > read_abs.out 2>&1; echo \"abs=$?\" >> codes\n\
             rm shot.txt\n\
             cat codes mount.out read.out read_abs.out > \"$PDO_OUTPUT_OUT\"\n\
             rm codes mount.out read.out read_abs.out\n"
        .to_string();
    let f = fixture([a, script("b")], |_| {}).await;
    let run_id = create_run(&f.daemon).await;
    let run = wait_for(
        &f.daemon,
        &run_id,
        "the Run to end",
        Duration::from_secs(90),
        |r| r["status"] == "completed" || r["status"] == "failed",
    )
    .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    let output = output_of(&f.daemon, &run_id);
    assert!(
        output.contains("mount=0") && output.contains("read=0") && output.contains("abs=0"),
        "{output}"
    );

    // The page is the daemon's copy, served once the node removed its folder
    // and ended.
    let pages = f.daemon.get_json("/pages").await;
    let page = pages
        .as_array()
        .and_then(|p| p.iter().find(|p| p["name"] == "proto").cloned())
        .unwrap_or_else(|| panic!("no page `proto`: {pages:#}"));
    let kept = f
        .daemon
        .repo_root()
        .canonicalize()
        .unwrap()
        .join(".pdo/pages");
    assert!(
        page["directory"]
            .as_str()
            .is_some_and(|d| Path::new(d).starts_with(&kept)),
        "{page:#}"
    );
    let client = reqwest::Client::new();
    let index = client
        .get(format!("{}/pages/proto/", f.daemon.url()))
        .send()
        .await
        .unwrap();
    assert_eq!(index.status(), 200);
    assert_eq!(index.text().await.unwrap(), "<h1>proto</h1>");
    let image = client
        .get(format!("{}/pages/proto/img/a.png", f.daemon.url()))
        .send()
        .await
        .unwrap();
    assert_eq!(image.text().await.unwrap(), "png");

    // The extension read its copy of the file, relative or absolute.
    let runner_side = PathBuf::from(
        run["runner_workspace"]
            .as_str()
            .unwrap_or_else(|| panic!("no runner_workspace: {run:#}")),
    );
    let reads: Vec<&str> = output.lines().filter(|l| l.ends_with("shot.txt")).collect();
    assert_eq!(reads.len(), 2, "{output}");
    for read in reads {
        assert!(!Path::new(read).starts_with(&runner_side), "{read}");
    }
    assert_eq!(output.matches("attached").count(), 2, "{output}");

    // Unmounted, the daemon's copy goes.
    let directory = PathBuf::from(page["directory"].as_str().unwrap());
    let gone = client
        .delete(format!("{}/pages/proto", f.daemon.url()))
        .send()
        .await
        .unwrap();
    assert_eq!(gone.status(), 200);
    assert!(!directory.exists());
}

/// `pdo page mount --replace` from a node on a Runner: the new folder is sent,
/// the daemon serves it in place of the first, whose copy goes.
#[tokio::test]
async fn a_node_on_a_runner_replaces_its_page_and_the_old_copy_goes() {
    let a = "#!/usr/bin/env bash\nset -u\n\
             mkdir -p proto\n\
             printf 'version 1' > proto/index.html\n\
             pdo page mount proto proto > /dev/null 2>&1; echo \"mount=$?\" >> codes\n\
             pdo page list > list.out 2>&1\n\
             printf 'version 2' > proto/index.html\n\
             pdo page mount proto proto --replace > /dev/null 2>&1; echo \"replace=$?\" >> codes\n\
             rm -rf proto\n\
             cat codes list.out > \"$PDO_OUTPUT_OUT\"\n\
             rm codes list.out\n"
        .to_string();
    let f = fixture([a, script("b")], |_| {}).await;
    let run_id = create_run(&f.daemon).await;
    let run = wait_for(
        &f.daemon,
        &run_id,
        "the Run to end",
        Duration::from_secs(90),
        |r| r["status"] == "completed" || r["status"] == "failed",
    )
    .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    let output = output_of(&f.daemon, &run_id);
    assert!(
        output.contains("mount=0") && output.contains("replace=0"),
        "{output}"
    );
    let first = output
        .lines()
        .find_map(|line| line.strip_prefix("proto\t"))
        .and_then(|rest| rest.split('\t').next())
        .unwrap_or_else(|| panic!("no first copy listed: {output}"));

    let index = reqwest::get(format!("{}/pages/proto/", f.daemon.url()))
        .await
        .unwrap();
    assert_eq!(index.text().await.unwrap(), "version 2");
    let pages = f.daemon.get_json("/pages").await;
    let now = pages[0]["directory"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert_ne!(now, first, "{pages:#}");
    assert!(Path::new(&now).exists());
    assert!(!Path::new(first).exists(), "the old copy goes: {first}");
    let events = f.daemon.get_json(&format!("/runs/{run_id}/events")).await;
    let replaced = events
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["payload"]["command"] == "page_mount.replaced")
        .count();
    assert_eq!(replaced, 1);
}

#[tokio::test]
async fn a_file_too_large_for_the_daemon_is_refused_saying_so() {
    let a = "#!/usr/bin/env bash\nset -u\n\
             truncate -s 60M big.bin\n\
             pdo ext test read big.bin > ext.out 2>&1; echo \"ext=$?\" >> codes\n\
             mkdir -p site && mv big.bin site/\n\
             pdo page mount site site > mount.out 2>&1; echo \"mount=$?\" >> codes\n\
             rm -rf site\n\
             cat codes ext.out mount.out > \"$PDO_OUTPUT_OUT\"\n\
             rm codes ext.out mount.out\n"
        .to_string();
    let f = fixture([a, script("b")], |_| {}).await;
    let run_id = create_run(&f.daemon).await;
    wait_for(
        &f.daemon,
        &run_id,
        "the Run to end",
        Duration::from_secs(90),
        |r| r["status"] == "completed" || r["status"] == "failed",
    )
    .await;
    let output = output_of(&f.daemon, &run_id);
    assert!(
        output.contains("ext=1") && output.contains("mount=1"),
        "both refused: {output}"
    );
    assert!(
        output.contains("`big.bin` holds 60 MB, more than the 50 MB"),
        "{output}"
    );
    assert!(output.contains("site` holds 60 MB"), "{output}");
    assert!(
        !f.control
            .cli_calls()
            .iter()
            .any(|c| c.args.first().is_some_and(|a| a == "read")),
        "the command never reached the extension"
    );
}
