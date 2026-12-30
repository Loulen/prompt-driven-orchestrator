//! The Dossier privé of a Run (CONTEXT.md), on a real daemon with the test
//! extension, which names it in a variable (`{run_private_dir}`).
//!
//! - Embedded: each Run, a child included, has its own folder, outside its
//!   worktree and closed to every other user; its sessions, a Retry's
//!   included, read its path in `PDO_RUN_PRIVATE_DIR` and in the extension's
//!   variable; the archive removes it, with what a session wrote there.
//! - A folder the archive cannot remove leaves the Run in Archivage
//!   incomplet, and the next teardown ends it.
//! - Provided: the Runner makes the folder on its side, or the extension does
//!   in its place, and it goes when the Run is archived; one that cannot be
//!   removed yet keeps the Run's workspace until it can.

use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use pdo::extension_api::{NodeEnv, RUN_PRIVATE_DIR};
use serde_json::{json, Value};

use crate::common::flow::{post_json, seed_solo, wait_node_status, wait_run_status};
use crate::common::{ensure_pdo_on_path, TestDaemon};
use crate::provided_runner::{
    agent_fixture_with, create_run, run_state, runner_worktree, wait_node, Fixture,
};
use crate::provided_runner_tentative::post;
use crate::test_extension::{Control, Refusal, TestExtension};

/// The tail of the agents: each session writes the two paths it was given in
/// `<seen>/<run>-<attempt>`, and a file in its folder; then it waits.
fn tail(seen: &Path) -> String {
    let file = format!("{}/$PDO_RUN_ID-$PDO_NODE_ITER-$PDO_ATTEMPT", seen.display());
    format!(
        "echo mine > \"$PDO_RUN_PRIVATE_DIR/kept-$PDO_ATTEMPT\"; \
         printf '%s\\n%s\\n' \"$PDO_RUN_PRIVATE_DIR\" \"$TOOL_CONFIG\" > \"{file}.part\"; \
         mv \"{file}.part\" \"{file}\"; sleep 600"
    )
}

fn names_the_folder() -> NodeEnv {
    [(
        "TOOL_CONFIG".to_string(),
        format!("{RUN_PRIVATE_DIR}/config"),
    )]
    .into()
}

/// What the session of `run_id`'s Tentative `iter`-`attempt` was given: its
/// folder, the extension's variable resolved to it.
async fn folder_seen(seen: &Path, run_id: &str, iter_attempt: &str) -> PathBuf {
    let file = seen.join(format!("{run_id}-{iter_attempt}"));
    until(|| file.exists(), &format!("{} written", file.display())).await;
    let text = std::fs::read_to_string(&file).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[1], format!("{}/config", lines[0]), "{text}");
    PathBuf::from(lines[0])
}

async fn until(done: impl Fn() -> bool, what: &str) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !done() {
        assert!(Instant::now() < deadline, "never: {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn mode(path: &Path) -> u32 {
    path.symlink_metadata().unwrap().mode() & 0o7777
}

fn set_mode(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// A daemon with the test extension naming the folder, and where its sessions
/// write what they were given.
async fn embedded() -> (TestDaemon, Control, tempfile::TempDir) {
    ensure_pdo_on_path();
    let seen = tempfile::tempdir().unwrap();
    let tail = tail(seen.path());
    let (ext, control) = TestExtension::new(Refusal::Nothing);
    let daemon = TestDaemon::spawn_configured(
        |repo| seed_solo(repo, &[("solo", false)]),
        move |root, config| {
            config.tmux_cmd_override = Some(tail);
            config.sandbox_home_override = Some(root.join("home"));
            pdo::compose(config, ext.boxed(), None).unwrap();
        },
    )
    .await
    .unwrap();
    control.launch.set_env(names_the_folder());
    (daemon, control, seen)
}

/// A Run of `solo`, its worker running; `parent`: a child of that Run.
async fn started(daemon: &TestDaemon, parent: Option<&str>) -> String {
    let mut request = reqwest::Client::new()
        .post(format!("{}/runs", daemon.url()))
        .json(&json!({
            "pipeline": "solo",
            "input": "go",
            "target_repo": daemon.target_repo(),
            "source_branch": "main",
        }));
    if let Some(parent) = parent {
        request = request
            .header("X-PDO-Session-Run-Id", parent)
            .header("X-PDO-Session-Node-Id", "worker");
    }
    let answer = request.send().await.unwrap();
    assert_eq!(answer.status(), 201);
    let run_id = answer.json::<Value>().await.unwrap()["run_id"]
        .as_str()
        .unwrap()
        .to_string();
    wait_node_status(daemon, &run_id, "worker", "running").await;
    run_id
}

async fn archive(daemon: &TestDaemon, run_id: &str) {
    let (code, body) = post_json(
        daemon,
        &format!("/runs/{run_id}/commands"),
        json!({ "kind": "cleanup_run", "force": true }),
    )
    .await;
    assert_eq!(code, 200, "{body}");
    daemon.teardowns_settled().await;
}

#[tokio::test]
async fn each_run_has_its_own_private_folder_until_its_archive() {
    let (daemon, _control, seen) = embedded().await;
    let one = started(&daemon, None).await;
    let child = started(&daemon, Some(&one)).await;
    let two = started(&daemon, None).await;

    let first = folder_seen(seen.path(), &one, "1-1").await;
    let childs = folder_seen(seen.path(), &child, "1-1").await;
    let second = folder_seen(seen.path(), &two, "1-1").await;

    let worktree = daemon.repo_root().join(".pdo/runs").join(&one);
    assert!(first.is_dir() && !first.starts_with(&worktree));
    assert_eq!(mode(&first), 0o700, "its owner's alone");
    assert_eq!(mode(first.parent().unwrap()), 0o700);
    assert!(first != childs && first != second && childs != second);

    // A Retry reads the same folder, with what the first attempt left there.
    let (code, body) = post_json(
        &daemon,
        &format!("/runs/{two}/nodes/worker/retry"),
        json!({}),
    )
    .await;
    assert_eq!(code, 200, "{body}");
    let retried = async {
        loop {
            let again = std::fs::read_dir(seen.path())
                .unwrap()
                .flatten()
                .filter_map(|e| e.file_name().into_string().ok())
                .find_map(|name| {
                    let rest = name.strip_prefix(&format!("{two}-"))?;
                    (rest != "1-1" && !rest.ends_with(".part")).then(|| rest.to_string())
                });
            if let Some(again) = again {
                break again;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    let again = tokio::time::timeout(Duration::from_secs(60), retried)
        .await
        .expect("the Retry's session never ran");
    assert_eq!(folder_seen(seen.path(), &two, &again).await, second);
    assert!(second.join("kept-1").is_file());

    // The path goes to the sessions, never to the journal of the Run.
    let events = daemon.get_json(&format!("/runs/{one}/events")).await;
    assert!(!events.to_string().contains(first.to_str().unwrap()));

    // Ended, the child can be archived with its parent; it can be reopened
    // until then, so its folder stays.
    let (code, body) = post_json(
        &daemon,
        &format!("/runs/{child}/commands"),
        json!({ "kind": "cancel_run" }),
    )
    .await;
    assert_eq!(code, 200, "{body}");
    wait_run_status(&daemon, &child, "halted").await;
    assert!(childs.is_dir(), "a Run ended keeps its folder");
    archive(&daemon, &one).await;
    assert!(!first.exists(), "gone with its Run");
    assert!(!childs.exists(), "archived with its parent");
    assert!(second.join("kept-1").is_file(), "another Run's stays");
    let run = daemon.get_json(&format!("/runs/{one}")).await;
    assert!(run.get("archive_incomplete").is_none(), "{run:#}");
}

#[tokio::test]
async fn a_private_folder_left_behind_is_an_incomplete_archive_until_it_goes() {
    let (daemon, _control, seen) = embedded().await;
    let run_id = started(&daemon, None).await;
    let folder = folder_seen(seen.path(), &run_id, "1-1").await;
    let base = folder.parent().unwrap().to_path_buf();
    set_mode(&base, 0o500);
    let probe = base.join("probe");
    if std::fs::write(&probe, "").is_ok() {
        // Root ignores these rights: there is nothing to show.
        let _ = std::fs::remove_file(probe);
        set_mode(&base, 0o700);
        return;
    }

    archive(&daemon, &run_id).await;

    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    let incomplete = &run["archive_incomplete"];
    let cause = incomplete["cause"].as_str().unwrap_or_default();
    assert!(cause.contains("private folder"), "{run:#}");
    assert_eq!(incomplete["left_on_disk"], json!([folder]), "{run:#}");
    assert!(
        !folder.join("kept-1").exists(),
        "what it held is gone already"
    );

    set_mode(&base, 0o700);
    daemon.resume_teardowns_tick().await;
    daemon.teardowns_settled().await;
    assert!(!folder.exists());
    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    assert!(run.get("archive_incomplete").is_none(), "{run:#}");
}

/// An agent Run on the provided Runner, `args` added to its command line: its
/// fixture, its id, the folder its session was given.
async fn provided(seen: &Path, args: Vec<String>) -> (Fixture, String, PathBuf) {
    let tail = tail(seen);
    let f = agent_fixture_with(|setup| {
        setup.tmux_cmd = Some(tail);
        setup.args = args;
    })
    .await;
    f.control.launch.set_env(names_the_folder());
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let folder = folder_seen(seen, &run_id, "1-1").await;
    (f, run_id, folder)
}

async fn archive_provided(f: &Fixture, run_id: &str) {
    let body = json!({ "kind": "cleanup_run", "force": true });
    post(f, &format!("/runs/{run_id}/commands"), body).await;
    f.daemon.teardowns_settled().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_provided_runner_makes_the_folder_on_its_side_and_removes_it() {
    let seen = tempfile::tempdir().unwrap();
    let (f, run_id, folder) = provided(seen.path(), vec![]).await;

    let root = f.daemon.repo_root().join("runner-root");
    assert!(folder.starts_with(&root), "{}", folder.display());
    let clone = runner_worktree(&f.daemon, &run_id).await;
    let workspace = run_state(&f.daemon, &run_id).await["runner_workspace"]
        .as_str()
        .map(PathBuf::from)
        .unwrap();
    assert!(clone.is_dir() && !folder.starts_with(&workspace));
    assert_eq!(mode(&folder), 0o700);
    assert!(
        !f.daemon.repo_root().join("home/.pdo/private").exists(),
        "none on the daemon's machine"
    );

    archive_provided(&f, &run_id).await;
    until(|| !folder.exists(), "the folder removed").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_extension_makes_and_removes_the_folders_of_its_runner() {
    let seen = tempfile::tempdir().unwrap();
    let base = tempfile::tempdir().unwrap();
    let arg = format!("--private-dirs={}", base.path().display());
    let (f, run_id, folder) = provided(seen.path(), vec![arg]).await;
    let calls = || std::fs::read_to_string(base.path().join("calls")).unwrap();

    assert_eq!(folder, base.path().join(&run_id));
    let created = format!("create {run_id}\n");
    assert!(
        calls().matches(&created).count() >= 2,
        "at the preparation, then before the session: {}",
        calls()
    );

    // It cannot remove it yet: the workspace stays, so that it is asked again.
    std::fs::write(base.path().join("stuck"), "").unwrap();
    let workspace = run_state(&f.daemon, &run_id).await["runner_workspace"]
        .as_str()
        .map(PathBuf::from)
        .unwrap();
    let removed = format!("remove {run_id}\n");
    archive_provided(&f, &run_id).await;
    until(|| calls().contains(&removed), "the removal asked").await;
    assert!(folder.is_dir());

    // The next Runs change what the Runner is entrusted: told again.
    std::fs::remove_file(base.path().join("stuck")).unwrap();
    let next = create_run(&f.daemon).await;
    wait_node(&f.daemon, &next, "w", "running").await;
    archive_provided(&f, &next).await;
    until(|| !folder.exists(), "the folder removed").await;
    until(|| !workspace.exists(), "then the workspace").await;
}
