//! The **Miroir des transcripts** of a Run on the embedded Runner (ADR draft
//! « l'archivage garde le Transcript », decision 1), through a real daemon:
//! once a Tentative ended, its conversation is copied into the Run's mirror,
//! and a Run that is no longer live reads it there.
//!
//! - a `claude` Run done: its harness's files deleted, its transcript, its
//!   search, its cost (subagents included) and Stats read the same, and the
//!   same again once it is archived;
//! - the same for a session given its own `CLAUDE_CONFIG_DIR`;
//! - a `pi` Run: readable while it runs, once done, its files deleted, and
//!   once archived;
//! - a sandboxed Run: copied from its staged home, readable once its staging
//!   and the host copy are gone;
//! - a Run cancelled then reopened: mirrored again, each line read and
//!   priced once;
//! - `pdo disk` counts the mirror of a Run under a Racine des Runs, outside
//!   its run dir.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::common::flow::{
    complete_node, create_run, post_json, seed_solo, solo_pipeline_yaml, wait_node_status,
    wait_run_status, write_pipeline,
};
use crate::common::{ensure_pdo_on_path, TestDaemon};
use crate::test_extension::{Control, Refusal, TestExtension};

const CLAUDE: &str = "mirror-claude";
const PI: &str = "mirror-pi";

fn seed(repo: &Path) -> anyhow::Result<()> {
    let pi = solo_pipeline_yaml(PI, false).replace(
        "    type: agent\n",
        "    type: agent\n    pin_harness: pi\n",
    );
    write_pipeline(repo, PI, &pi)?;
    seed_solo(repo, &[(CLAUDE, false)])
}

/// A daemon with the test extension, its sessions `exec sleep 600`, its home
/// `<repo>/home`.
async fn daemon() -> (TestDaemon, Control) {
    ensure_pdo_on_path();
    let (ext, control) = TestExtension::new(Refusal::Nothing);
    let daemon = TestDaemon::spawn_configured(seed, move |root, config| {
        config.sandbox_home_override = Some(root.join("home"));
        pdo::compose(config, ext.boxed(), None).unwrap();
    })
    .await
    .unwrap();
    (daemon, control)
}

fn home(daemon: &TestDaemon) -> PathBuf {
    daemon.repo_root().join("home")
}

fn worktree(daemon: &TestDaemon, run_id: &str) -> PathBuf {
    daemon
        .repo_root()
        .join(".pdo/runs")
        .join(run_id)
        .join("worktree")
}

fn mirror(daemon: &TestDaemon, run_id: &str) -> PathBuf {
    daemon
        .repo_root()
        .join(".pdo/runs")
        .join(run_id)
        .join("transcripts")
}

/// One priced `claude` line: `input` opus tokens (× $5/MTok).
fn priced(id: &str, input: u64) -> String {
    format!(
        "{{\"type\":\"assistant\",\"uuid\":\"{id}\",\"timestamp\":\"2026-12-17T10:00:01Z\",\
         \"requestId\":\"r-{id}\",\"message\":{{\"id\":\"{id}\",\"role\":\"assistant\",\
         \"model\":\"claude-opus-4-8\",\"usage\":{{\"input_tokens\":{input},\"output_tokens\":0}},\
         \"content\":[{{\"type\":\"text\",\"text\":\"rolled\"}}]}}}}\n"
    )
}

/// A `claude` conversation of `sid` in the project folder `project`: a
/// user message holding a word to search, $5 of opus, and a subagent of $5.
fn write_claude(project: &Path, sid: &str) {
    std::fs::create_dir_all(project.join(sid).join("subagents")).unwrap();
    let user = "{\"type\":\"user\",\"uuid\":\"u1\",\"timestamp\":\"2026-12-17T10:00:00Z\",\
                \"message\":{\"role\":\"user\",\"content\":\"roll the gnocchi\"}}\n";
    std::fs::write(
        project.join(format!("{sid}.jsonl")),
        format!("{user}{}", priced("m1", 1_000_000)),
    )
    .unwrap();
    std::fs::write(
        project.join(sid).join("subagents/agent-a1.jsonl"),
        priced("m2", 1_000_000),
    )
    .unwrap();
}

async fn texts(daemon: &TestDaemon, run_id: &str) -> Vec<String> {
    let page = daemon
        .get_json(&format!(
            "/runs/{run_id}/nodes/worker/transcript?iter=1&after=0&limit=200"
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

async fn stats_usd(daemon: &TestDaemon, pipeline: &str) -> Option<f64> {
    let stats = daemon
        .get_json("/stats/cost?from=1970-01-01T00:00:00Z&to=2100-01-01T00:00:00Z&bucket=day")
        .await;
    stats["by_pipeline"]
        .as_array()?
        .iter()
        .find(|row| row["name"] == pipeline)?["usd"]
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

/// Wait until every file of `paths` exists.
async fn wait_files(paths: &[PathBuf]) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !paths.iter().all(|p| p.is_file()) {
        assert!(Instant::now() < deadline, "never mirrored: {paths:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Archive `run_id`, forced: its work is merged nowhere.
async fn archive(daemon: &TestDaemon, run_id: &str) {
    let (status, body) = post_json(
        daemon,
        &format!("/runs/{run_id}/commands"),
        json!({ "kind": "cleanup_run", "force": true }),
    )
    .await;
    assert!((200..300).contains(&status), "cleanup_run: {status} {body}");
    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    assert_eq!(run["status"], "archived", "{run}");
    // The archive answers before its teardown, which copies the transcripts.
    daemon.teardowns_settled().await;
}

fn durable(run_id: &str) -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap())
        .join(".pdo/runs")
        .join(run_id)
}

/// What a Run's reads show: its transcript's texts, its cost, its search.
async fn reads(daemon: &TestDaemon, run_id: &str) -> (Vec<String>, Option<f64>, u64) {
    (
        texts(daemon, run_id).await,
        cost(daemon, run_id).await,
        search_matches(daemon, run_id, "gnocchi").await,
    )
}

/// A `claude` Run whose worker wrote its conversation in the `projects/`
/// root `projects` (`None`: the home's), done and mirrored; its id and its
/// live project folder.
async fn done_claude_run(daemon: &TestDaemon, projects: Option<PathBuf>) -> (String, PathBuf) {
    let run_id = create_run(daemon, CLAUDE).await;
    wait_node_status(daemon, &run_id, "worker", "running").await;
    let sid = daemon.pinned_session_id(&run_id, "worker").await;
    let folder = pdo_harness::claude_transcript::encode_working_dir(&worktree(daemon, &run_id));
    let project = projects
        .unwrap_or_else(|| home(daemon).join(".claude/projects"))
        .join(&folder);
    write_claude(&project, &sid);
    let (status, body) = complete_node(daemon, &run_id, "worker").await;
    assert_eq!(status, 200, "{body}");
    wait_run_status(daemon, &run_id, "completed").await;
    let mirrored = mirror(daemon, &run_id).join(&folder);
    wait_files(&[
        mirrored.join(format!("{sid}.jsonl")),
        mirrored.join(&sid).join("subagents/agent-a1.jsonl"),
    ])
    .await;
    (run_id, project)
}

#[tokio::test]
async fn a_local_run_reads_from_its_mirror_once_its_harness_deleted_its_files() {
    let (daemon, _control) = daemon().await;
    let (run_id, project) = done_claude_run(&daemon, None).await;
    let before = reads(&daemon, &run_id).await;
    assert!(before.0.iter().any(|t| t.contains("gnocchi")), "{before:?}");
    assert_eq!((before.1, before.2), (Some(10.0), 1), "{before:?}");
    let stats = stats_usd(&daemon, CLAUDE).await;
    assert_eq!(stats, Some(10.0));

    // Claude Code's retention: its files of the Run are gone.
    std::fs::remove_dir_all(&project).unwrap();
    assert_eq!(reads(&daemon, &run_id).await, before);
    assert_eq!(stats_usd(&daemon, CLAUDE).await, stats);

    archive(&daemon, &run_id).await;
    assert!(durable(&run_id).join("transcripts").is_dir());
    assert_eq!(reads(&daemon, &run_id).await, before);
    let _ = std::fs::remove_dir_all(durable(&run_id));
}

#[tokio::test]
async fn a_session_given_its_own_claude_config_dir_is_mirrored_too() {
    let (daemon, control) = daemon().await;
    let config_dir = home(&daemon).join("test/alice");
    control.launch.set_env(
        [(
            "CLAUDE_CONFIG_DIR".to_string(),
            config_dir.to_string_lossy().into_owned(),
        )]
        .into_iter()
        .collect(),
    );
    let (run_id, project) = done_claude_run(&daemon, Some(config_dir.join("projects"))).await;
    let before = reads(&daemon, &run_id).await;
    assert_eq!((before.1, before.2), (Some(10.0), 1), "{before:?}");

    std::fs::remove_dir_all(&project).unwrap();
    assert_eq!(reads(&daemon, &run_id).await, before);

    archive(&daemon, &run_id).await;
    assert_eq!(reads(&daemon, &run_id).await, before);
    let _ = std::fs::remove_dir_all(durable(&run_id));
}

#[tokio::test]
async fn a_pi_run_reads_while_it_runs_once_done_and_once_archived() {
    let (daemon, _control) = daemon().await;
    let run_id = create_run(&daemon, PI).await;
    wait_node_status(&daemon, &run_id, "worker", "running").await;
    let sid = daemon.pinned_session_id(&run_id, "worker").await;
    let wt = worktree(&daemon, &run_id);
    let folder = pdo_harness::adapters::transcripts::conversation_dir_name("pi", &wt).unwrap();
    let sessions = home(&daemon).join(".pi/agent/sessions").join(&folder);
    std::fs::create_dir_all(&sessions).unwrap();
    let file = format!("2026-12-17T10-00-00-000Z_{sid}.jsonl");
    std::fs::write(
        sessions.join(&file),
        format!(
            "{{\"type\":\"session\",\"id\":\"{sid}\",\"cwd\":\"{}\"}}\n\
             {{\"type\":\"message\",\"id\":\"u1\",\"message\":{{\"role\":\"user\",\
             \"content\":[{{\"type\":\"text\",\"text\":\"roll the gnocchi\"}}]}}}}\n\
             {{\"type\":\"message\",\"id\":\"m1\",\"message\":{{\"role\":\"assistant\",\
             \"model\":\"claude-sonnet-5\",\"provider\":\"openrouter\",\"content\":[{{\"type\":\"text\",\
             \"text\":\"rolled\"}}],\"usage\":{{\"input\":1000,\"output\":10,\"totalTokens\":1010,\
             \"cost\":{{\"total\":0.5}}}},\"stopReason\":\"stop\"}}}}\n",
            wt.display()
        ),
    )
    .unwrap();
    let live = reads(&daemon, &run_id).await;
    assert!(live.0.iter().any(|t| t.contains("gnocchi")), "{live:?}");
    assert_eq!((live.1, live.2), (Some(0.5), 1), "{live:?}");

    let (status, body) = complete_node(&daemon, &run_id, "worker").await;
    assert_eq!(status, 200, "{body}");
    wait_run_status(&daemon, &run_id, "completed").await;
    let mirrored = mirror(&daemon, &run_id)
        .join(".pi/agent/sessions")
        .join(&folder);
    wait_files(&[mirrored.join(&file)]).await;
    assert_eq!(reads(&daemon, &run_id).await, live);

    std::fs::remove_dir_all(&sessions).unwrap();
    assert_eq!(reads(&daemon, &run_id).await, live);
    archive(&daemon, &run_id).await;
    assert_eq!(reads(&daemon, &run_id).await, live);
    let _ = std::fs::remove_dir_all(durable(&run_id));
}

#[tokio::test]
async fn pdo_disk_counts_the_mirror_of_a_run_outside_its_run_dir() {
    let (daemon, _control) = daemon().await;
    let root = tempfile::tempdir().unwrap();
    let resp = reqwest::Client::new()
        .put(format!("{}/settings", daemon.url()))
        .json(&json!({ "runs_root": root.path().to_string_lossy() }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let run_id = create_run(&daemon, CLAUDE).await;
    wait_node_status(&daemon, &run_id, "worker", "running").await;
    let repo_name = daemon.repo_root().file_name().unwrap().to_owned();
    let run_dir = root.path().join(repo_name).join(&run_id);
    let sid = daemon.pinned_session_id(&run_id, "worker").await;
    let folder = pdo_harness::claude_transcript::encode_working_dir(&run_dir.join("worktree"));
    write_claude(&home(&daemon).join(".claude/projects").join(&folder), &sid);
    let out = run_dir.join("worktree/.pdo/artifacts/worker/iter-1/out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("output.md"), "done\n").unwrap();
    let (status, body) = post_json(
        &daemon,
        &format!("/runs/{run_id}/nodes/worker/done"),
        json!({ "iter": 1 }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    wait_run_status(&daemon, &run_id, "completed").await;
    let mirrored = mirror(&daemon, &run_id);
    wait_files(&[mirrored.join(&folder).join(format!("{sid}.jsonl"))]).await;

    daemon.measure_disk_tick().await;
    let health = daemon.get_json("/disk/health").await;
    let run = health["runs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["run_id"] == run_id.as_str())
        .unwrap_or_else(|| panic!("the Run is listed: {health}"))
        .clone();
    let walk = |dir: &Path| {
        pdo_runner::adapters::disk::walk_footprint(dir)
            .unwrap()
            .footprint_bytes
    };
    assert_eq!(
        run["footprint_bytes"].as_u64(),
        Some(walk(&run_dir) + walk(&mirrored)),
        "{run}"
    );
}

#[tokio::test]
async fn a_sandboxed_run_is_mirrored_from_its_staged_home() {
    ensure_pdo_on_path();
    let (_fake, docker, _log) = crate::sandbox_observability::write_live_docker();
    let daemon = TestDaemon::spawn_with_docker_and_tmux_override(
        seed,
        docker,
        Some("exec sleep 600".to_string()),
    )
    .await
    .unwrap();
    let resp = reqwest::Client::new()
        .post(format!("{}/runs", daemon.url()))
        .json(&json!({
            "pipeline": CLAUDE,
            "input": "go",
            "target_repo": daemon.target_repo(),
            "sandbox": "minimal",
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 201);
    let run_id = resp.json::<Value>().await.unwrap()["run_id"]
        .as_str()
        .unwrap()
        .to_string();
    wait_node_status(&daemon, &run_id, "worker", "running").await;
    // The daemon's home is its repository here.
    let staged = daemon
        .repo_root()
        .join(".pdo/sandbox")
        .join(&run_id)
        .join("claude-home/projects");
    let deadline = Instant::now() + Duration::from_secs(20);
    while !staged.parent().unwrap().is_dir() {
        assert!(Instant::now() < deadline, "no staged home");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let sid = daemon.pinned_session_id(&run_id, "worker").await;
    let folder = pdo_harness::claude_transcript::encode_working_dir(&worktree(&daemon, &run_id));
    write_claude(&staged.join(&folder), &sid);
    let (status, body) = complete_node(&daemon, &run_id, "worker").await;
    assert_eq!(status, 200, "{body}");
    wait_run_status(&daemon, &run_id, "completed").await;
    wait_files(&[mirror(&daemon, &run_id)
        .join(&folder)
        .join(format!("{sid}.jsonl"))])
    .await;
    let before = reads(&daemon, &run_id).await;
    assert_eq!((before.1, before.2), (Some(10.0), 1), "{before:?}");

    // Its staging purged and its merged copy deleted by the harness.
    let _ = std::fs::remove_dir_all(staged.join(&folder));
    let _ = std::fs::remove_dir_all(daemon.repo_root().join(".claude/projects").join(&folder));
    assert_eq!(reads(&daemon, &run_id).await, before);
}

/// Wait until the file `path` holds `needle`.
async fn wait_holding(path: &Path, needle: &str) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !std::fs::read_to_string(path).is_ok_and(|s| s.contains(needle)) {
        assert!(Instant::now() < deadline, "{path:?} never held {needle}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test]
async fn a_reopened_run_is_mirrored_again_without_a_duplicate() {
    let (daemon, _control) = daemon().await;
    let run_id = create_run(&daemon, CLAUDE).await;
    wait_node_status(&daemon, &run_id, "worker", "running").await;
    let sid = daemon.pinned_session_id(&run_id, "worker").await;
    let folder = pdo_harness::claude_transcript::encode_working_dir(&worktree(&daemon, &run_id));
    let project = home(&daemon).join(".claude/projects").join(&folder);
    write_claude(&project, &sid);
    let (status, body) = post_json(
        &daemon,
        &format!("/runs/{run_id}/commands"),
        json!({ "kind": "cancel_run" }),
    )
    .await;
    assert_eq!(status, 200, "cancel_run: {body}");
    wait_run_status(&daemon, &run_id, "halted").await;
    let mirrored = mirror(&daemon, &run_id).join(&folder);
    wait_files(&[mirrored.join(format!("{sid}.jsonl"))]).await;
    let first = reads(&daemon, &run_id).await;
    assert_eq!((first.1, first.2), (Some(10.0), 1), "{first:?}");

    // Reopened: the worker runs again and talks on, $5 more.
    let (status, body) = post_json(
        &daemon,
        &format!("/runs/{run_id}/commands"),
        json!({ "kind": "reopen_run" }),
    )
    .await;
    assert_eq!(status, 200, "reopen_run: {body}");
    let run = wait_node_status(&daemon, &run_id, "worker", "running").await;
    let iter = run["nodes"]["worker"]["iter"].as_i64().unwrap();
    let again = daemon.pinned_session_id(&run_id, "worker").await;
    let file = project.join(format!("{again}.jsonl"));
    let mut talked = std::fs::read_to_string(&file).unwrap_or_default();
    talked.push_str(&priced("m3", 1_000_000));
    std::fs::write(&file, talked).unwrap();
    crate::common::flow::write_out_artifact_at(&daemon, &run_id, "worker", iter);
    let (status, body) = post_json(
        &daemon,
        &format!("/runs/{run_id}/nodes/worker/done"),
        json!({ "iter": iter }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    wait_run_status(&daemon, &run_id, "completed").await;
    wait_holding(&mirrored.join(format!("{again}.jsonl")), "\"m3\"").await;

    // The node reads its latest conversation, each line once; the Run's
    // cost counts both conversations, each once.
    let after = reads(&daemon, &run_id).await;
    let expected = if again == sid { first.0.len() + 1 } else { 1 };
    assert_eq!(after.0.len(), expected, "{after:?}");
    assert_eq!(after.1, Some(15.0), "{after:?}");
    std::fs::remove_dir_all(&project).unwrap();
    assert_eq!(reads(&daemon, &run_id).await, after);
    let mirrored_files = walkdir_count(&mirror(&daemon, &run_id));
    assert_eq!(mirrored_files, if again == sid { 2 } else { 3 });
}

/// The files under `dir`, recursively.
fn walkdir_count(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| {
            if e.path().is_dir() {
                walkdir_count(&e.path())
            } else {
                1
            }
        })
        .sum()
}

/// A `pi` session of `sid` in `sessions`, priced `usd`, under its own
/// message ids; its file name.
fn write_pi(sessions: &Path, wt: &Path, sid: &str, usd: f64) -> String {
    std::fs::create_dir_all(sessions).unwrap();
    let file = format!("2026-12-17T10-00-00-000Z_{sid}.jsonl");
    std::fs::write(
        sessions.join(&file),
        format!(
            "{{\"type\":\"session\",\"id\":\"{sid}\",\"cwd\":\"{}\"}}\n\
             {{\"type\":\"message\",\"id\":\"m-{sid}\",\"message\":{{\"role\":\"assistant\",\
             \"model\":\"claude-sonnet-5\",\"provider\":\"openrouter\",\"content\":[{{\"type\":\"text\",\
             \"text\":\"rolled\"}}],\"usage\":{{\"input\":1000,\"output\":10,\"totalTokens\":1010,\
             \"cost\":{{\"total\":{usd}}}}},\"stopReason\":\"stop\"}}}}\n",
            wt.display()
        ),
    )
    .unwrap();
    file
}

/// A Tentative relaunched in place (`restart_node`) had two sessions: the
/// catch-up of a mirror that missed the first reap (a Run started before the
/// mirror existed, the daemon stopped then) copies both, so once the Run is
/// done its cost still counts the first one.
#[tokio::test]
async fn a_restarted_tentative_mirrors_each_of_its_sessions() {
    let (daemon, _control) = daemon().await;
    let run_id = create_run(&daemon, PI).await;
    wait_node_status(&daemon, &run_id, "worker", "running").await;
    let first = daemon.pinned_session_id(&run_id, "worker").await;
    let wt = worktree(&daemon, &run_id);
    let folder = pdo_harness::adapters::transcripts::conversation_dir_name("pi", &wt).unwrap();
    let sessions = home(&daemon).join(".pi/agent/sessions").join(&folder);
    let first_file = write_pi(&sessions, &wt, &first, 0.5);

    let (status, body) = post_json(
        &daemon,
        &format!("/runs/{run_id}/commands"),
        json!({ "kind": "restart_node", "node_id": "worker", "iter": 1 }),
    )
    .await;
    assert_eq!(status, 200, "restart_node: {body}");
    let deadline = Instant::now() + Duration::from_secs(20);
    let second = loop {
        let sid = daemon.pinned_session_id(&run_id, "worker").await;
        if sid != first {
            break sid;
        }
        assert!(
            Instant::now() < deadline,
            "the restart pinned no new session"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    wait_node_status(&daemon, &run_id, "worker", "running").await;
    let second_file = write_pi(&sessions, &wt, &second, 0.25);
    let _ = std::fs::remove_dir_all(mirror(&daemon, &run_id));
    let (status, body) = complete_node(&daemon, &run_id, "worker").await;
    assert_eq!(status, 200, "{body}");
    wait_run_status(&daemon, &run_id, "completed").await;

    let mirrored = mirror(&daemon, &run_id)
        .join(".pi/agent/sessions")
        .join(&folder);
    wait_files(&[mirrored.join(&first_file), mirrored.join(&second_file)]).await;
    std::fs::remove_dir_all(&sessions).unwrap();
    assert_eq!(cost(&daemon, &run_id).await, Some(0.75));
}
