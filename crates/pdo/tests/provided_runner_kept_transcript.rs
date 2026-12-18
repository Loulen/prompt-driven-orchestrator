//! The **Transcript gardé** (ADR draft « l'archivage garde le Transcript »):
//! archiving a Run copies its Miroir des transcripts into its durable store,
//! secrets masked, before anything of it is removed.
//!
//! - a Run on a provided Runner, archived: its transcript reads the same
//!   (the secret masked), its cost and Stats are the same, its search finds
//!   a word of it; its mirror is gone; `forget` removes the kept copy;
//! - a copy that cannot be written keeps the Run's folder and its mirror,
//!   and the Run, archived, carries its Archivage incomplet; its transcript
//!   still reads from the mirror;
//! - under a Racine des Runs the mirror, kept in the repository, does not
//!   outlive the archive.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::common::flow::post_json;
use crate::common::TestDaemon;
use crate::provided_runner::{
    agent_fixture, create_run, events, runner_worktree, wait_for, wait_node, Fixture, PIPELINE,
};

/// The tail of the agent session on the Runner: waits for `GO`, completes,
/// keeps its session.
const WAIT_THEN_COMPLETE: &str = "while [ ! -f GO ]; do sleep 0.2; done; pdo complete; sleep 600";

/// A fake GitLab token the conversation shows, assembled at run time: no
/// literal in the sources has the shape of a real token.
fn token() -> String {
    ["glp", "at-", "Zz9Yy8Xx7Ww6Vv5Uu4Tt"].concat()
}

/// The conversation: a user message holding the token and a word to search,
/// then an assistant message of 1 MTok of opus input ($5).
fn conversation() -> String {
    format!(
        "{{\"type\":\"user\",\"uuid\":\"u1\",\"timestamp\":\"2026-12-17T10:00:00Z\",\
         \"message\":{{\"role\":\"user\",\"content\":\"push the gnocchi with {}\"}}}}\n\
         {{\"type\":\"assistant\",\"uuid\":\"a1\",\"timestamp\":\"2026-12-17T10:00:01Z\",\
         \"requestId\":\"r-1\",\"message\":{{\"id\":\"m1\",\"role\":\"assistant\",\
         \"model\":\"claude-opus-4-8\",\"usage\":{{\"input_tokens\":1000000,\"output_tokens\":0}},\
         \"content\":[{{\"type\":\"text\",\"text\":\"pushed\"}}]}}}}\n",
        token()
    )
}

/// The texts of node `w`'s transcript, as the daemon reads it.
async fn texts(daemon: &TestDaemon, run_id: &str) -> Vec<String> {
    let page = daemon
        .get_json(&format!(
            "/runs/{run_id}/nodes/w/transcript?iter=1&after=0&limit=200"
        ))
        .await;
    page["entries"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|e| e["text"].as_str().map(String::from))
        .collect()
}

async fn cost(daemon: &TestDaemon, run_id: &str) -> Option<f64> {
    daemon.get_json(&format!("/runs/{run_id}")).await["cost"]["usd"].as_f64()
}

async fn stats_usd(daemon: &TestDaemon) -> Option<f64> {
    let stats = daemon
        .get_json("/stats/cost?from=1970-01-01T00:00:00Z&to=2100-01-01T00:00:00Z&bucket=day")
        .await;
    stats["by_pipeline"]
        .as_array()?
        .iter()
        .find(|row| row["name"] == PIPELINE)?["usd"]
        .as_f64()
}

async fn search_matches(daemon: &TestDaemon, run_id: &str, q: &str) -> u64 {
    let resp = reqwest::Client::new()
        .get(format!("{}/runs/{run_id}/transcripts/search", daemon.url()))
        .query(&[("q", q)])
        .send()
        .await
        .unwrap();
    let body: Value = resp.json().await.unwrap();
    body["matched"].as_u64().unwrap_or(0)
}

/// A command on `run_id`, the teardown it queued done.
async fn command(daemon: &TestDaemon, run_id: &str, body: Value) -> (u16, Value) {
    let answer = post_json(daemon, &format!("/runs/{run_id}/commands"), body).await;
    daemon.teardowns_settled().await;
    answer
}

fn durable(daemon: &TestDaemon, run_id: &str) -> PathBuf {
    daemon.durable_run_dir(run_id)
}

fn mirror(daemon: &TestDaemon, run_id: &str) -> PathBuf {
    daemon
        .repo_root()
        .join(".pdo/runs")
        .join(run_id)
        .join("transcripts")
}

/// Every file under `dir`, read as text.
fn all_text(dir: &Path) -> String {
    let mut out = String::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.push_str(&all_text(&path));
        } else {
            out.push_str(&std::fs::read_to_string(&path).unwrap_or_default());
        }
    }
    out
}

/// A Run on the Runner whose node `w` wrote [`conversation`], ended.
async fn ended_run(f: &Fixture) -> String {
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    let sid = f.daemon.pinned_session_id(&run_id, "w").await;
    let project = f
        .daemon
        .repo_root()
        .join("runner-home/.claude/projects")
        .join(pdo_harness::claude_transcript::encode_working_dir(&clone));
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join(format!("{sid}.jsonl")), conversation()).unwrap();
    let out = clone.join(".pdo/artifacts/w/iter-1/out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("output.md"), "done\n").unwrap();
    std::fs::write(clone.join("GO"), "").unwrap();
    wait_for(
        &f.daemon,
        &run_id,
        "the Run's end",
        Duration::from_secs(60),
        |r| r["status"] == "completed",
    )
    .await;
    // The Fin de nœud wrote the mirror; the cost reads from it.
    let deadline = Instant::now() + Duration::from_secs(30);
    while cost(&f.daemon, &run_id).await != Some(5.0) {
        assert!(Instant::now() < deadline, "the Run's cost never read $5");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    run_id
}

#[tokio::test]
async fn an_archived_run_on_a_provided_runner_keeps_its_transcript_masked_and_its_cost() {
    let f = agent_fixture(WAIT_THEN_COMPLETE).await;
    let run_id = ended_run(&f).await;
    let before = texts(&f.daemon, &run_id).await;
    assert!(
        before.iter().any(|t| t.contains(&token())),
        "the live transcript is raw: {before:?}"
    );
    assert_eq!(search_matches(&f.daemon, &run_id, "gnocchi").await, 1);
    let stats_before = stats_usd(&f.daemon).await;
    assert_eq!(stats_before, Some(5.0));

    // Its commit is merged nowhere: only force archives it (Travail retenu).
    let (status, body) = command(
        &f.daemon,
        &run_id,
        json!({ "kind": "cleanup_run", "force": true }),
    )
    .await;
    assert_eq!(status, 200, "{body}");

    // The Transcript gardé: the same entries, the token masked.
    let kept = durable(&f.daemon, &run_id).join("transcripts");
    assert!(kept.is_dir(), "no Transcript gardé at {}", kept.display());
    assert!(!all_text(&kept).contains(&token()));
    let masked: Vec<String> = before
        .iter()
        .map(|t| t.replace(&token(), pdo_harness::domain::secret_mask::MARKER))
        .collect();
    assert_eq!(texts(&f.daemon, &run_id).await, masked);
    assert_eq!(cost(&f.daemon, &run_id).await, Some(5.0));
    assert_eq!(stats_usd(&f.daemon).await, stats_before);
    assert_eq!(search_matches(&f.daemon, &run_id, "gnocchi").await, 1);
    assert!(!mirror(&f.daemon, &run_id).exists(), "the mirror stays");
    let run = f.daemon.get_json(&format!("/runs/{run_id}")).await;
    assert_eq!(run["status"], "archived", "{run:#}");
    assert!(run.get("archive_incomplete").is_none(), "{run:#}");

    // Forgotten: nothing of it is left in its durable store.
    let forgotten = reqwest::Client::new()
        .delete(format!("{}/runs/{run_id}", f.daemon.url()))
        .send()
        .await
        .unwrap();
    assert_eq!(forgotten.status(), 200);
    assert!(!durable(&f.daemon, &run_id).exists());
}

#[tokio::test]
async fn a_transcript_that_cannot_be_kept_leaves_the_run_folder_and_says_so() {
    let f = agent_fixture(WAIT_THEN_COMPLETE).await;
    let run_id = ended_run(&f).await;
    let before = texts(&f.daemon, &run_id).await;
    // Where the copy goes, a file: it cannot land.
    std::fs::create_dir_all(durable(&f.daemon, &run_id)).unwrap();
    std::fs::write(
        durable(&f.daemon, &run_id).join("transcripts"),
        "in the way",
    )
    .unwrap();

    // Its commit is merged nowhere: only force archives it (Travail retenu).
    let (status, body) = command(
        &f.daemon,
        &run_id,
        json!({ "kind": "cleanup_run", "force": true }),
    )
    .await;
    assert_eq!(status, 200, "{body}");

    let run = f.daemon.get_json(&format!("/runs/{run_id}")).await;
    assert_eq!(run["status"], "archived", "{run:#}");
    let incomplete = &run["archive_incomplete"];
    assert!(
        incomplete["cause"]
            .as_str()
            .is_some_and(|c| c.contains("transcripts")),
        "{run:#}"
    );
    let run_dir = f.daemon.repo_root().join(".pdo/runs").join(&run_id);
    assert_eq!(
        incomplete["left_on_disk"],
        json!([run_dir.to_string_lossy()]),
        "{run:#}"
    );
    assert!(mirror(&f.daemon, &run_id).is_dir(), "the mirror is lost");
    assert!(events(&f.daemon, &run_id)
        .await
        .iter()
        .any(|e| e["kind"] == "run_archive_incomplete"));
    // The transcript reads from the mirror left.
    assert_eq!(texts(&f.daemon, &run_id).await, before);
    assert_eq!(cost(&f.daemon, &run_id).await, Some(5.0));

    std::fs::remove_dir_all(durable(&f.daemon, &run_id)).unwrap();
    std::fs::remove_dir_all(&run_dir).unwrap();
}
