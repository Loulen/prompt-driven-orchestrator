//! The Agent de support takes no place of the daemon's machine: under a session
//! cap of 1, or an embedded Runner whose only place is taken, it opens all the
//! same, and what shares the cap with it (a session of an extension, the items
//! of a collection) is counted once each, as without it. An agent an earlier
//! version left, outside any Run, is closed as the daemon starts.

use std::path::Path;
use std::time::Duration;

use serde_json::{json, Value};

use crate::common::{ensure_pdo_on_path, flow, lock_session_cap, TestDaemon};
use crate::hosted_sessions::{delete_as, in_path, open_as, post_as, serve_on, session_when, tmux};
use crate::support_agent::{daemon, fake, DESCRIPTORS};
use crate::test_extension::runners::Answer;
use crate::test_extension::{Control, Refusal, TestExtension};

const SUPPORT: &str = "/sessions/support";

async fn opens(daemon: &TestDaemon) -> Value {
    let body = json!({ "choice": fake(), "question": "what is running?" });
    let (status, agent) = post_as(&daemon.url(), SUPPORT, "alice", Some(body)).await;
    assert_eq!(status, 201, "{agent}");
    assert_eq!(agent["phase"], "ready", "{agent:#}");
    agent
}

async fn live(daemon: &TestDaemon) -> Value {
    daemon.get_json("/sessions").await["live"].clone()
}

#[tokio::test]
async fn at_a_cap_of_one_it_opens_beside_a_session_and_takes_its_place_from_nobody() {
    let _cap = lock_session_cap("1");
    let envs = tempfile::tempdir().unwrap();
    let (daemon, _control) = daemon(envs.path()).await;
    let url = daemon.url();
    let session = |key: &str| {
        let mut body = in_path(key, "agent", envs.path());
        body["harness"] = json!("fake");
        body
    };

    // Open first, it leaves the only place to the session.
    opens(&daemon).await;
    assert_eq!(live(&daemon).await, 0);
    let (status, one) = open_as(&url, "alice", session("one")).await;
    assert_eq!(status, 201, "{one}");
    session_when(&url, "one", |s| s["state"] == "running").await;
    assert_eq!(live(&daemon).await, 1);

    // The place taken, it opens again; the next session waits for its turn.
    let (status, closed) = delete_as(&url, SUPPORT, "alice").await;
    assert_eq!(status, 200, "{closed}");
    opens(&daemon).await;
    assert_eq!(live(&daemon).await, 1);
    let (_, two) = open_as(&url, "alice", session("two")).await;
    let why = two["waiting"]["reason"].as_str().unwrap_or_default();
    assert!(why.contains("1 of 1"), "{two:#}");

    // Its end frees nothing; the session's end does.
    let (status, _) = delete_as(&url, SUPPORT, "alice").await;
    assert_eq!(status, 200);
    tokio::time::sleep(Duration::from_millis(500)).await;
    let still = session_when(&url, "two", |_| true).await;
    assert_eq!(still["state"], "starting", "{still:#}");
    let (status, _) = delete_as(&url, "/ext/test/sessions/one", "alice").await;
    assert_eq!(status, 200);
    session_when(&url, "two", |s| s["state"] == "running").await;
    assert_eq!(live(&daemon).await, 1);
}

#[tokio::test]
async fn the_only_place_of_the_embedded_runner_taken_it_opens_there() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, control) = daemon(envs.path()).await;
    control.runners.answer(Answer::EmbeddedPlaces(1));
    // A folder of the daemon's machine asks no provider: one without.
    let mut body =
        json!({ "key": "one", "kind": "agent", "harness": "fake", "folder": { "kind": "empty" } });
    let (status, one) = open_as(&daemon.url(), "alice", body.clone()).await;
    assert_eq!(status, 201, "{one}");
    opens(&daemon).await;
    let asked = control.runners.requests().pop().unwrap();
    assert!(asked.holds_no_place, "{asked:?}");
    body["key"] = json!("two");
    let (_, two) = open_as(&daemon.url(), "alice", body).await;
    assert_eq!(two["state"], "starting", "its place is taken: {two:#}");
}

/// A collection of three items, a session and the agent of the daemon.
async fn with_a_collection() -> (TestDaemon, Control) {
    ensure_pdo_on_path();
    let (extension, control) = TestExtension::new(Refusal::Nothing);
    let daemon = TestDaemon::spawn_configured(
        |root| {
            let file = root.join("home/.pdo/harnesses/descriptors.yaml");
            std::fs::create_dir_all(file.parent().unwrap())?;
            std::fs::write(file, DESCRIPTORS)?;
            crate::collection_lap_death::three(root)
        },
        move |root, config| {
            config.sandbox_home_override = Some(root.join("home"));
            config.tmux_cmd_override = Some("exec sleep 600".into());
            pdo::compose(config, extension.boxed(), None).unwrap();
        },
    )
    .await
    .unwrap();
    (daemon, control)
}

/// The items of the collection of `run_id` that have a session.
fn items_at_work(daemon: &TestDaemon, run_id: &str) -> usize {
    (1..=3)
        .filter(|iter| {
            flow::tmux_session_exists(daemon, &flow::session_name(run_id, "item", *iter))
        })
        .count()
}

async fn until_items(daemon: &TestDaemon, run_id: &str, count: usize) {
    for _ in 0..300 {
        if items_at_work(daemon, run_id) == count {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!(
        "{} items at work, not {count}",
        items_at_work(daemon, run_id)
    );
}

#[tokio::test]
async fn a_session_and_a_collection_share_the_cap_each_agent_counted_once_and_it_not_at_all() {
    let _cap = lock_session_cap("3");
    let (daemon, _control) = with_a_collection().await;
    let url = daemon.url();
    let folder = tempfile::tempdir().unwrap();

    let (status, one) = open_as(&url, "alice", in_path("one", "agent", folder.path())).await;
    assert_eq!(status, 201, "{one}");
    session_when(&url, "one", |s| s["state"] == "running").await;
    opens(&daemon).await;
    assert_eq!(live(&daemon).await, 1, "the session alone");

    // Two places are left: two items of three.
    let run_id = flow::create_run(&daemon, "fanout").await;
    until_items(&daemon, &run_id, 2).await;
    assert_eq!(live(&daemon).await, 3);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(items_at_work(&daemon, &run_id), 2, "the cap holds");

    // The session gives its place to the third one.
    let (status, _) = delete_as(&url, "/ext/test/sessions/one", "alice").await;
    assert_eq!(status, 200);
    until_items(&daemon, &run_id, 3).await;
    assert_eq!(live(&daemon).await, 3);
}

#[tokio::test]
async fn the_agent_an_earlier_version_left_is_closed_as_the_daemon_starts() {
    let root = tempfile::tempdir().unwrap();
    let envs = tempfile::tempdir().unwrap();
    let (first, _) = serve_on(root.path(), 0, envs.path()).await;
    let port = first.addr.port();
    first.task.abort();
    let _ = first.task.await;
    let socket = pdo_session::domain::names::tmux_socket_name(port);
    let left = [
        "new-session",
        "-d",
        "-s",
        "pdo-support-operator",
        "sleep 600",
    ];
    assert!(tmux(&socket, &left).status.success());

    let (_second, _) = serve_on(root.path(), port, envs.path()).await;
    let gone = || {
        let has = ["has-session", "-t", "=pdo-support-operator"];
        !tmux(&socket, &has).status.success()
    };
    for _ in 0..100 {
        if gone() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("it still runs in {}", Path::new(&socket).display());
}
