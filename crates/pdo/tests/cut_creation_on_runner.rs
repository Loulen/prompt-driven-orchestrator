//! A daemon stopped around the launch of the first node of a Run on a provided
//! Runner (CORE-776), which lives on. The next daemon asks it for the same
//! Tentative:
//!
//! - the Runner was never asked for it: it launches the agent;
//! - it was, the daemon never had its answer: it launches no second one.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use pdo::extension_api::Extension;
use serde_json::{json, Value};

use crate::common::TestDaemon;
use crate::cut_creation::{close, At, Holder};
use crate::provided_runner::{events, run_state, PIPELINE};
use crate::provided_runner_first_report::{daemon_at, provider, until};
use crate::test_extension::runners::RUNNER;
use crate::test_extension::{Control, TestExtension};

struct World {
    root: tempfile::TempDir,
    control: Control,
}

impl World {
    /// Each agent writes a line in `agents`, then works for long.
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let agent = format!(
            "echo here >> '{}'; while :; do sleep 1; done",
            root.path().join("agents").display()
        );
        let control = provider(root.path(), |setup| setup.tmux_cmd = Some(agent));
        Self { root, control }
    }

    fn root(&self) -> &Path {
        self.root.path()
    }

    fn agents(&self) -> usize {
        std::fs::read_to_string(self.root().join("agents")).map_or(0, |a| a.lines().count())
    }

    /// The file that says the session of the first node never opened.
    fn mark(&self, run_id: &str) -> std::path::PathBuf {
        let session = pdo_session::domain::names::node_session_name(run_id, "w", 1);
        let run_dir = self.root().join(".pdo/runs").join(run_id);
        run_dir.join(format!(".unopened-{session}"))
    }

    /// A Run created on a first daemon, with `before` its extension, and that
    /// daemon stopped as its process killed once `then` returns.
    async fn stopped<F: std::future::Future<Output = ()>>(
        &self,
        before: Option<Box<dyn Extension>>,
        then: impl FnOnce(String) -> F,
    ) -> String {
        let (at, driven) = (self.root().to_path_buf(), self.control.clone());
        let (runtime, first) = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(4)
                .enable_all()
                .build()
                .unwrap();
            let mut extensions: Vec<_> = before.into_iter().collect();
            extensions.extend(TestExtension::driven_by(&driven).boxed());
            let daemon = TestDaemon::spawn_at_with_extensions(&at, extensions);
            let daemon = runtime.block_on(daemon).unwrap();
            (runtime, daemon)
        })
        .join()
        .unwrap();
        let body = json!({ "pipeline": PIPELINE, "input": "hello", "target_repo": self.root() });
        let created = reqwest::Client::new()
            .post(format!("{}/runs", first.url()))
            .json(&body)
            .send()
            .await
            .unwrap();
        let created: Value = created.json().await.unwrap();
        let run_id = created["run_id"].as_str().unwrap().to_string();
        then(run_id.clone()).await;

        // As in a process that is no more, a launch still in flight writes
        // nothing: the database is closed, and it never hears of its link.
        close(&first).await;
        self.control.runners.hold(RUNNER, true);
        drop(first);
        runtime.shutdown_background();
        self.control.runners.daemon_ended(RUNNER);
        self.control.runners.hold(RUNNER, false);
        run_id
    }
}

/// The next daemon gave the start back, and asked for the node again.
async fn asked_again(next: &TestDaemon, run_id: &str) {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        let log = events(next, run_id).await;
        if log.iter().filter(|e| e["kind"] == "node_started").count() == 2 {
            return;
        }
        assert!(std::time::Instant::now() < deadline, "{log:#?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn assert_one_agent_at_work(w: &World, next: &TestDaemon, run_id: &str) {
    until("the agent", || w.agents() > 0).await;
    // Long enough for a second one, and for its launch to be answered.
    tokio::time::sleep(Duration::from_secs(2)).await;
    next.run_stale_detection_tick().await;
    assert_eq!(w.agents(), 1);
    let run = run_state(next, run_id).await;
    assert_eq!(run["nodes"]["w"]["status"], "running", "{run:#}");
    assert_eq!(run["runner"], RUNNER, "{run:#}");
    let log = events(next, run_id).await;
    let interrupted = log.iter().any(|e| e["kind"] == "node_interrupted");
    assert!(!interrupted, "{log:#?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_node_its_runner_was_never_asked_for_starts_there() {
    let w = World::new();
    let _guard = w.control.runners.guard();
    // Held until the test ends: what it held stays so, as in a dead process.
    let reached = Arc::new(AtomicBool::new(false));
    let holder = Holder {
        at: At::Launch,
        reached: Arc::downgrade(&reached),
    };
    let run_id = w
        .stopped(Some(Box::new(holder)), |_| {
            until("the launch to be held", || reached.load(Ordering::SeqCst))
        })
        .await;

    // Stopped a little later: the start reserved, its Runner not asked yet.
    std::fs::write(w.mark(&run_id), "").unwrap();
    let url = format!("sqlite://{}/.pdo/pdo.db", w.root().display());
    let log = sqlx::SqlitePool::connect(&url).await.unwrap();
    sqlx::query(
        "INSERT INTO events (run_id, ts, kind, node_id, iter, payload) \
         VALUES (?, '2026-12-31T12:00:00.000Z', 'node_started', 'w', 1, '{\"attempt\":1}')",
    )
    .bind(&run_id)
    .execute(&log)
    .await
    .unwrap();
    log.close().await;

    let next = daemon_at(w.root(), &w.control).await;
    asked_again(&next, &run_id).await;
    assert_one_agent_at_work(&w, &next, &run_id).await;
    assert!(!w.mark(&run_id).exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_its_runner_was_opening_at_the_stop_is_the_only_one() {
    let w = World::new();
    let _guard = w.control.runners.guard();
    w.control.runners.launch_as(600_000);
    let run_id = w
        .stopped(None, |run_id| async {
            let mark = w.mark(&{ run_id });
            until("the first node to be reserved", || mark.exists()).await;
            // Asked of its Runner by then: the request leaves at once.
            tokio::time::sleep(Duration::from_secs(2)).await;
        })
        .await;
    assert!(w.mark(&run_id).exists());
    assert_eq!(w.agents(), 0);

    let next = daemon_at(w.root(), &w.control).await;
    asked_again(&next, &run_id).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    w.control.runners.launch_as(0);
    assert_one_agent_at_work(&w, &next, &run_id).await;
}
