//! The places of the embedded Runner, kept by the provider of the Runners: a
//! Run without a repository counts there as any other.
//!
//! - it is asked about as a Run with a repository is, and what becomes of both
//!   (their wait, their pause, their end, their archive) reaches the provider
//!   alike: what it needs to count a place and to free it;
//! - full, the embedded Runner has the next Runs wait with the reason, nothing
//!   of them started, with a repository or without; each leaves when a place
//!   is signalled.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::common::TestDaemon;
use crate::provided_runner::{
    agent_fixture, create_run, events, fixture, run_state, wait_for, wait_node, worktree, Fixture,
};
use crate::provided_runner_no_repository::{create_in, mirror, project};
use crate::provided_runner_resume_point::post;
use crate::test_extension::runners::Answer;
use pdo::extension_api::WaitReason;

/// The kinds of the events of `run_id` that reached the provider, in order;
/// without `pipeline_modified`, which the watcher of the pipeline files sends
/// at a moment of its own, whatever becomes of the Run.
fn told(f: &Fixture, run_id: &str) -> Vec<String> {
    f.control
        .events()
        .iter()
        .filter(|e| e["type"] == "event" && e["event"]["run_id"] == run_id)
        .filter_map(|e| e["event"]["kind"].as_str().map(String::from))
        .filter(|kind| kind != "pipeline_modified")
        .collect()
}

/// Until the provider was told `kind` of `run_id`.
async fn is_told(f: &Fixture, run_id: &str, kind: &str) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !told(f, run_id).iter().any(|k| k == kind) {
        assert!(
            Instant::now() < deadline,
            "never told {kind}: {:?}",
            told(f, run_id)
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// `w` at work, then waiting for a person, the Run paused, resumed, stopped
/// and archived; it cannot be set aside.
async fn lives_and_goes(f: &Fixture, run_id: &str) {
    wait_node(&f.daemon, run_id, "w", "running").await;
    let commands = format!("/runs/{run_id}/commands");
    let wait = format!("/runs/{run_id}/nodes/w/wait-user");
    post(&f.daemon, &wait, json!({ "message": "which colour?" })).await;
    is_told(f, run_id, "node_awaiting_user").await;

    // On the embedded Runner, no place of a provided one to give back.
    let aside = reqwest::Client::new()
        .post(format!("{}/runs/{run_id}/set-aside", f.daemon.url()))
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(aside.status(), 409);
    let aside: Value = aside.json().await.unwrap();
    assert_eq!(aside["error"], "embedded_runner", "{aside}");

    for (kind, told) in [
        ("pause_run", "run_paused"),
        ("resume_run", "run_resumed"),
        ("cancel_run", "run_halted"),
        ("cleanup_run", "run_archived"),
    ] {
        post(&f.daemon, &commands, json!({ "kind": kind })).await;
        is_told(f, run_id, told).await;
    }
}

#[tokio::test]
async fn the_provider_learns_the_same_of_an_embedded_run_with_or_without_a_repository() {
    let f = agent_fixture("exec sleep 600").await;
    f.control.runners.answer(Answer::Embedded);
    let with = create_run(&f.daemon).await;
    lives_and_goes(&f, &with).await;
    let without = create_in(&f, &project(&f.daemon).await).await;
    lives_and_goes(&f, &without).await;

    // Asked once each, with the same facts but the repository.
    let asked = f.control.runners.requests();
    let [a, b] = asked.as_slice() else {
        panic!("asked once per Run: {asked:?}");
    };
    assert_eq!((&a.run_id, &b.run_id), (&with, &without));
    assert_eq!((a.without_repository, b.without_repository), (false, true));
    assert!(!a.harnesses.is_empty(), "{a:?}");
    assert_eq!(a.harnesses, b.harnesses);
    assert_eq!(a.harness, b.harness);
    assert!(b.project_id.is_some(), "{b:?}");

    // Then told the same, in the same order; no Affectation in the journal of
    // a Run created on the embedded Runner, nor one to forget.
    let (of_with, of_without) = (told(&f, &with), told(&f, &without));
    assert_eq!(of_with, of_without);
    assert_eq!(of_with[0], "run_started", "{of_with:?}");
    assert!(!of_with.iter().any(|k| k == "run_assigned"), "{of_with:?}");
    assert!(f.control.runners.forgotten().is_empty());
}

/// `a` ends once its folder holds `GO`.
fn holds_its_place() -> [String; 2] {
    let head = "#!/usr/bin/env bash\nset -euo pipefail\n";
    [
        format!("{head}while [ ! -f GO ]; do sleep 0.05; done\necho done > \"$PDO_OUTPUT_OUT\"\n"),
        format!("{head}echo done > \"$PDO_OUTPUT_OUT\"\n"),
    ]
}

/// A Run created, with its folder on the embedded Runner.
struct Held {
    run_id: String,
    folder: PathBuf,
}

async fn with_repository(f: &Fixture) -> Held {
    let run_id = create_run(&f.daemon).await;
    let folder = worktree(&f.daemon, &run_id);
    Held { run_id, folder }
}

async fn without_repository(f: &Fixture, project: &str) -> Held {
    let run_id = create_in(f, project).await;
    let folder = mirror(&f.daemon, &run_id).join("work");
    Held { run_id, folder }
}

const FULL: &str = "The machine of the daemon is full.";

/// The Run waits with the reason, and nothing of it started.
async fn waits(daemon: &TestDaemon, held: &Held) {
    let run = run_state(daemon, &held.run_id).await;
    assert_eq!(run["status"], "waiting_for_runner", "{run:#}");
    assert_eq!(run["waiting"]["reason"], FULL, "{run:#}");
    let kinds: Vec<Value> = events(daemon, &held.run_id)
        .await
        .into_iter()
        .map(|e| e["kind"].clone())
        .collect();
    assert!(!kinds.contains(&json!("node_started")), "{kinds:?}");
}

/// `held` runs on the embedded Runner.
async fn runs(daemon: &TestDaemon, held: &Held) {
    let run = wait_node(daemon, &held.run_id, "a", "running").await;
    assert_eq!(run["status"], "running", "{run:#}");
    assert!(run["runner"].is_null(), "{run:#}");
}

/// `held` ends by itself.
async fn ends(daemon: &TestDaemon, held: &Held) {
    std::fs::write(held.folder.join("GO"), "").unwrap();
    let limit = Duration::from_secs(60);
    let run = wait_for(daemon, &held.run_id, "the Run to end", limit, |r| {
        r["status"] == "completed" || r["status"] == "failed"
    })
    .await;
    assert_eq!(run["status"], "completed", "{run:#}");
}

#[tokio::test]
async fn a_run_without_a_repository_takes_a_place_of_the_embedded_runner_and_waits_for_one() {
    let f = fixture(holds_its_place(), |_| {}).await;
    f.control
        .runners
        .say_why_it_waits(Some(WaitReason::new(FULL)));
    // One place, which the provider counts by what it is asked and told.
    f.control.runners.answer(Answer::EmbeddedPlaces(1));

    let project = project(&f.daemon).await;
    let first = without_repository(&f, &project).await;
    runs(&f.daemon, &first).await;
    let second = with_repository(&f).await;
    let third = without_repository(&f, &project).await;
    let fourth = with_repository(&f).await;
    for waiting in [&second, &third, &fourth] {
        waits(&f.daemon, waiting).await;
    }

    // Each end frees the place for the next one alone.
    ends(&f.daemon, &first).await;
    runs(&f.daemon, &second).await;
    waits(&f.daemon, &third).await;
    ends(&f.daemon, &second).await;
    runs(&f.daemon, &third).await;
    waits(&f.daemon, &fourth).await;
    ends(&f.daemon, &third).await;
    runs(&f.daemon, &fourth).await;
    ends(&f.daemon, &fourth).await;
}
