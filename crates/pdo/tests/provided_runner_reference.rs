//! The Dépôt de référence of a provided Runner (CORE-443): the Runs of one
//! repository are cloned through one bare repository the Runner keeps under
//! its root, updated by a fetch, instead of each downloading the whole.
//!
//! - two Runs of one repository share one Dépôt de référence, which holds the
//!   second Run's branch; each clone pushes to the real remote; the Run's
//!   journal says how long each clone took and what it did with the Dépôt;
//! - once the remote refuses the Runner, a Run fails with git's cause,
//!   though the Dépôt de référence holds the repository: nothing is served;
//! - `--reference off`, the Runs are cloned as before and no Dépôt de
//!   référence is left on the Runner.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use crate::common::flow::git;
use crate::common::TestDaemon;
use crate::provided_runner::{
    create_run, events, fixture, runner_worktree, script, wait_for, PIPELINE,
};
use crate::test_extension::runners::RUNNER;

/// The Runner's directory of Dépôts de référence.
fn references(daemon: &TestDaemon) -> PathBuf {
    daemon
        .repo_root()
        .join("runner-root")
        .join(RUNNER)
        .join(".reference")
}

/// The bare repositories under `dir`.
fn kept(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "git"))
                .collect()
        })
        .unwrap_or_default()
}

async fn completed(daemon: &TestDaemon) -> String {
    let run_id = create_run(daemon).await;
    let run = wait_for(
        daemon,
        &run_id,
        "the Run to complete",
        Duration::from_secs(90),
        |r| r["status"] == "completed" || r["status"] == "failed",
    )
    .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    assert_eq!(run["runner"], RUNNER, "{run:#}");
    run_id
}

#[tokio::test]
async fn two_runs_of_one_repository_share_its_reference_repository() {
    let f = fixture([script("a"), script("b")], |_| {}).await;
    let first = completed(&f.daemon).await;
    let second = completed(&f.daemon).await;

    let kept = kept(&references(&f.daemon));
    assert_eq!(kept.len(), 1, "one Dépôt de référence: {kept:?}");
    let branches = git(&kept[0], &["for-each-ref", "--format=%(refname)"]);
    for run in [&first, &second] {
        assert!(
            branches.contains(&format!("refs/heads/pdo/run-{run}")),
            "fetched into the Dépôt de référence: {branches}"
        );
    }
    for (run, reference) in [(&first, "created"), (&second, "fetched")] {
        let assigned = events(&f.daemon, run)
            .await
            .into_iter()
            .find(|e| e["kind"] == "run_assigned")
            .expect("the Run's Affectation is in its journal");
        let payload = &assigned["payload"];
        assert_eq!(payload["reference"], reference, "{assigned:#}");
        assert!(payload["prepared_in_ms"].is_u64(), "{assigned:#}");
    }
    let clone = runner_worktree(&f.daemon, &second).await;
    let origin = git(&clone, &["remote", "get-url", "origin"]);
    assert!(
        origin.ends_with("remote.git"),
        "the clone pushes to the remote, not to the Dépôt de référence: {origin}"
    );
}

#[tokio::test]
async fn a_runner_the_remote_refuses_serves_nothing_from_its_reference_repository() {
    let f = fixture([script("a"), script("b")], |_| {}).await;
    completed(&f.daemon).await;
    assert_eq!(kept(&references(&f.daemon)).len(), 1);

    // From now on the remote refuses the Runner's git.
    let gitconfig = f.daemon.repo_root().join("runner-home/.gitconfig");
    let mut config = std::fs::read_to_string(&gitconfig).unwrap();
    config.push_str("[protocol \"file\"]\n\tallow = never\n");
    std::fs::write(&gitconfig, config).unwrap();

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
    // Answered at its Affectation, the Run fails once its clone is refused.
    assert_eq!(status, 201, "{body}");
    let run_id = body["run_id"].as_str().unwrap();
    let run = wait_for(
        &f.daemon,
        run_id,
        "the preparation to end",
        Duration::from_secs(60),
        |r| r["status"] != "preparing",
    )
    .await;
    assert_eq!(run["status"], "failed", "{run:#}");
    let error = run["failure_reason"].as_str().unwrap_or_default();
    assert!(
        error.contains("transport 'file' not allowed"),
        "the failure carries git's cause: {error}"
    );
    let asked = f.control.runners.requests();
    let refused = &asked.last().unwrap().run_id;
    assert!(
        !f.daemon
            .repo_root()
            .join("runner-root")
            .join(RUNNER)
            .join(refused)
            .exists(),
        "nothing of the Dépôt de référence was served"
    );
}

#[tokio::test]
async fn without_sharing_the_runs_are_cloned_as_before_and_no_reference_stays() {
    let f = fixture([script("a"), script("b")], |setup| {
        setup.args = vec!["--reference".into(), "off".into()];
    })
    .await;
    completed(&f.daemon).await;
    assert!(
        !references(&f.daemon).exists(),
        "no Dépôt de référence on a Runner « sans partage »"
    );
}
