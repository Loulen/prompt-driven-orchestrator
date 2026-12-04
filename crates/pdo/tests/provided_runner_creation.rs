//! Creating a Run on a Runner an extension provides, safely:
//!
//! - a provider whose link writes from a task of the daemon's tokio runtime
//!   (its `send` only wakes that task) gets its frames while a Run is
//!   created, on a multi-thread runtime;
//! - a clone the Runner refuses fails the Run en préparation (CORE-441) with
//!   the cause git gave, naming the Runner; the provider is told to forget
//!   its Affectation and the branch pushed for it is deleted from the remote;
//! - a node relaunched on the same Runner, come back with its disk, starts
//!   again from the last pushed commit, not from what it committed unpushed.

use std::time::Duration;

use serde_json::{json, Value};

use crate::common::flow::git;
use crate::provided_runner::{
    create_run, events, fixture, remote_branch, script, wait_for, wait_node, worktree, PIPELINE,
};
use crate::test_extension::runners::{RUNNER, RUNNER_NAME};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_link_written_from_a_task_of_the_daemons_runtime_carries_the_creation_of_a_run() {
    let f = fixture([script("a"), script("b")], |setup| setup.writer_task = true).await;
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
    assert_eq!(run["runner"], RUNNER, "{run:#}");
    assert!(remote_branch(f.daemon.repo_root(), &run_id).is_some());
}

#[tokio::test]
async fn a_clone_the_runner_refuses_fails_the_run_with_its_cause_and_forgets_its_affectation() {
    let f = fixture([script("a"), script("b")], |setup| {
        // The Runner's git refuses every local repository: its clone fails.
        std::fs::create_dir_all(&setup.home).unwrap();
        std::fs::write(
            setup.home.join(".gitconfig"),
            "[user]\n\temail = runner@example.com\n\tname = Runner\n\
             [protocol \"file\"]\n\tallow = never\n",
        )
        .unwrap();
    })
    .await;
    // The remote logs every ref it receives: the Run's branch was pushed.
    let received = f.daemon.repo_root().join("remote.git/received.log");
    let hook = f.daemon.repo_root().join("remote.git/hooks/post-receive");
    std::fs::write(
        &hook,
        format!(
            "#!/usr/bin/env bash\nwhile read -r old new ref; do echo \"$ref\" >> '{}'; done\n",
            received.display()
        ),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let resp = reqwest::Client::new()
        .post(format!("{}/runs", f.daemon.url()))
        .json(&json!({
            "pipeline": PIPELINE,
            "input": "hello",
            "target_repo": f.daemon.target_repo(),
        }))
        .send()
        .await
        .unwrap();
    let status = resp.status();
    let body: Value = resp.json().await.unwrap();
    // Answered at its Affectation (CORE-441); the Runner refused its clone
    // afterwards, and the Run failed with why (CORE-405).
    assert_eq!(status, 201, "{body}");
    let run_id = body["run_id"].as_str().unwrap().to_string();
    let run = wait_for(
        &f.daemon,
        &run_id,
        "the preparation to fail",
        Duration::from_secs(60),
        |r| r["status"] != "preparing",
    )
    .await;
    assert_eq!(run["status"], "failed", "{run:#}");
    let error = run["failure_reason"].as_str().unwrap_or_default();
    assert!(
        error.contains(&format!(
            "the Runner `{RUNNER_NAME}` could not take the Run"
        )) && error.contains("transport 'file' not allowed"),
        "the failure names the Runner and carries git's cause: {error}"
    );
    let started = events(&f.daemon, &run_id)
        .await
        .iter()
        .any(|e| e["kind"] == "node_started");
    assert!(!started, "no node started");

    let asked = f.control.runners.requests();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(asked[0].run_id, run_id);
    assert_eq!(
        f.control.runners.forgotten(),
        vec![run_id.clone()],
        "the provider frees the Run's place"
    );
    // The branch pushed for the Runner is gone with the Run (CORE-405).
    let branch = format!("refs/heads/pdo/run-{run_id}");
    let log = std::fs::read_to_string(&received).unwrap_or_default();
    assert_eq!(
        log.lines().filter(|l| *l == branch).count(),
        2,
        "pushed, then deleted: {log}"
    );
    assert_eq!(
        remote_branch(f.daemon.repo_root(), &run_id),
        None,
        "no branch of a Run that does not exist stays on the remote"
    );
}

/// `b`, on its first attempt, commits without pushing and hangs; after
/// that, it finishes. The mark lives beside the Run's worktree, untracked.
const COMMITS_UNPUSHED_THEN_HANGS: &str = "#!/usr/bin/env bash\nset -euo pipefail\n\
     if [ ! -f ../attempted ]; then\n\
       touch ../attempted\n\
       echo unpushed > unpushed.txt\n\
       git add unpushed.txt\n\
       git commit -q -m unpushed\n\
       sleep 600\n\
     fi\n\
     echo 'b was here' > b.txt\n\
     printf 'output of b on %s\\n' \"$(pwd)\" > \"$PDO_OUTPUT_OUT\"\n";

#[tokio::test]
async fn a_node_relaunched_on_its_runner_back_with_its_disk_starts_from_the_last_pushed_commit() {
    let f = fixture(
        [script("a"), COMMITS_UNPUSHED_THEN_HANGS.to_string()],
        |setup| setup.relaunch_to = Some(RUNNER.to_string()),
    )
    .await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "a", "completed").await;
    wait_node(&f.daemon, &run_id, "b", "running").await;
    let pushed = remote_branch(f.daemon.repo_root(), &run_id).expect("a's commit pushed");
    let clone = crate::provided_runner::runner_worktree(&f.daemon, &run_id).await;
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while !git(&clone, &["log", "--format=%s", "-1"]).contains("unpushed") {
        assert!(std::time::Instant::now() < deadline, "b never committed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    f.control.runners.kill(RUNNER);
    wait_for(
        &f.daemon,
        &run_id,
        "b interrupted",
        Duration::from_secs(30),
        |r| r["nodes"]["b"]["status"] == "interrupted",
    )
    .await;
    let resp = reqwest::Client::new()
        .post(format!("{}/runs/{run_id}/commands", f.daemon.url()))
        .json(&json!({ "kind": "recover_node", "node_id": "b", "iter": 1 }))
        .send()
        .await
        .unwrap();
    let status = resp.status();
    let body: Value = resp.json().await.unwrap_or(Value::Null);
    assert!(status.is_success(), "{status}: {body}");

    let run = wait_for(
        &f.daemon,
        &run_id,
        "the Run to complete",
        Duration::from_secs(90),
        |r| r["status"] == "completed" || r["status"] == "failed",
    )
    .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    assert_eq!(
        run["runner"], RUNNER,
        "relaunched on the same Runner: {run:#}"
    );
    let relaunched = events(&f.daemon, &run_id)
        .await
        .into_iter()
        .rfind(|e| e["kind"] == "run_assigned")
        .unwrap();
    assert_eq!(relaunched["payload"]["relaunch_of"], RUNNER);

    // b ran again on top of the commit pushed before the loss: the unpushed
    // one is gone, on the Runner as in the mirror.
    for tree in [worktree(&f.daemon, &run_id), clone] {
        assert_eq!(git(&tree, &["rev-parse", "HEAD~1"]), pushed, "{tree:?}");
        let log = git(&tree, &["log", "--format=%s"]);
        assert!(!log.contains("unpushed"), "{tree:?}: {log}");
        assert!(!tree.join("unpushed.txt").exists(), "{tree:?}");
    }
}
