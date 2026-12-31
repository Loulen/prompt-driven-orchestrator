//! The creation of a Run the stop of the daemon cut before its first node
//! (CORE-776): the next daemon finishes it, without a gesture.
//!
//! Each test stops a first daemon, as its process killed, at one point of the
//! creation: an extension that never answers holds it there (`Holder`), or a
//! `docker` that never ends. The next daemon, over the same instance, runs the
//! test extension, also its provider of Runners.
//!
//! - cut in the call of the extensions, at the launch of the first node, or
//!   while its container is prepared: the Run starts, once, and completes; the
//!   extensions had their call, with its data, before the first node;
//! - the Affectation is asked again: a provided Runner, a wait, a refusal; an
//!   imposed container stays imposed;
//! - an extension installed in its own process gets its call too;
//! - a second stop during the resumption starts nothing twice;
//! - a paused Run stays paused; a nested daemon finishes the creations too.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use pdo::extension_api::{
    Actor, Attributes, EntityRef, Extension, Manifest, NodeEnv, NodeLaunch, ResourceKind,
};
use serde_json::{json, Value};

use crate::common::{ensure_pdo_on_path, TestDaemon};
use crate::extension_installed::{install, stage, staging_area};
use crate::provided_runner::{events, run_state, script, seed, wait_for, PIPELINE, YAML};
use crate::test_extension::runners::{Answer, RunnerSetup, RUNNER};
use crate::test_extension::{Control, Refusal, TestExtension};

/// Where a [`Holder`] holds the creation.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum At {
    /// In the call of the extensions: the `RunStarted` is written, nothing
    /// else.
    Creation,
    /// In the launch of the first node, before its `NodeStarted`.
    Launch,
}

/// An extension whose hook does not return while the test holds `reached`: the
/// creation stops there.
pub(crate) struct Holder {
    pub(crate) at: At,
    pub(crate) reached: Weak<AtomicBool>,
}

impl Holder {
    /// Out of the runtime's workers: held on one of them, it would keep the
    /// tasks queued there, and the database waits for the connection one of
    /// them gives back before it closes ([`close`]).
    fn hold(&self, at: At) {
        if self.at == at {
            tokio::task::block_in_place(|| {
                while let Some(reached) = self.reached.upgrade() {
                    reached.store(true, Ordering::SeqCst);
                    drop(reached);
                    std::thread::park_timeout(Duration::from_millis(50));
                }
            });
        }
    }
}

impl Extension for Holder {
    fn manifest(&self) -> Manifest {
        Manifest::new("holder", "Holder", "0.0.0")
    }
    fn on_create(&self, _actor: &Actor, entity: &EntityRef) -> Attributes {
        if entity.kind == ResourceKind::Run {
            self.hold(At::Creation);
        }
        Attributes::new()
    }
    fn node_env(&self, _launch: &NodeLaunch) -> NodeEnv {
        self.hold(At::Launch);
        NodeEnv::new()
    }
}

/// A daemon on a runtime of its own: stopped, all it was doing dies with it.
struct Booted {
    runtime: Dying,
    daemon: TestDaemon,
    control: Control,
    /// The creation reached the point where it is held.
    reached: Arc<AtomicBool>,
}

/// A runtime that never waits for what it was doing, however the test ends.
struct Dying(Option<tokio::runtime::Runtime>);

impl Drop for Dying {
    fn drop(&mut self) {
        if let Some(runtime) = self.0.take() {
            runtime.shutdown_background();
        }
    }
}

/// How a daemon of these tests is started.
#[derive(Default)]
struct Boot {
    hold: Option<At>,
    answer: Answer,
    /// The disk of its provided Runner, if it has one.
    runner: Option<PathBuf>,
    docker: Option<String>,
    nested: bool,
}

/// An instance and its repository, over which daemons follow one another.
struct Instance(tempfile::TempDir);

impl Instance {
    fn new() -> Self {
        ensure_pdo_on_path();
        let root = tempfile::tempdir().unwrap();
        seed(YAML, vec![("a", script("a")), ("b", script("b"))])(root.path()).unwrap();
        Self(root)
    }

    fn root(&self) -> &Path {
        self.0.path()
    }

    fn boot(&self, boot: Boot) -> Booted {
        let root = self.root().to_path_buf();
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(4)
                .enable_all()
                .build()
                .unwrap();
            let reached = Arc::new(AtomicBool::new(false));
            let (test, control) = TestExtension::new(Refusal::Nothing);
            control.runners.answer(boot.answer);
            if let Some(disk) = &boot.runner {
                control.runners.enable(RunnerSetup::under(disk));
            }
            let mut extensions = test.boxed();
            if let Some(at) = boot.hold {
                let holder = Holder {
                    at,
                    reached: Arc::downgrade(&reached),
                };
                extensions.insert(0, Box::new(holder));
            }
            let (docker, nested) = (boot.docker, boot.nested);
            let daemon = runtime
                .block_on(TestDaemon::spawn_at_configured(
                    &root,
                    extensions,
                    |config| {
                        config.docker_cmd_override = docker;
                        config.nested_daemon = nested;
                    },
                ))
                .unwrap();
            Booted {
                runtime: Dying(Some(runtime)),
                daemon,
                control,
                reached,
            }
        })
        .join()
        .unwrap()
    }

    fn run_body(&self) -> Value {
        json!({
            "pipeline": PIPELINE,
            "input": "hello",
            "target_repo": self.root(),
            "extensions": { "test": { "cle": "valeur" } },
        })
    }

    /// The Run of `body`, whose creation `first` holds, then its daemon killed.
    async fn cut(&self, first: Booted, body: Value) -> String {
        let run_id = first.creating(body).await;
        until("the creation to be held", || {
            first.reached.load(Ordering::SeqCst)
        })
        .await;
        first.kill().await;
        run_id
    }

    /// A Run cut in the call of the extensions.
    async fn cut_at(&self, at: At) -> String {
        let first = self.boot(Boot {
            hold: Some(at),
            ..Boot::default()
        });
        self.cut(first, self.run_body()).await
    }
}

impl Booted {
    /// Ask for the Run of `body`, whose creation may never answer: its id, once
    /// it exists.
    async fn creating(&self, body: Value) -> String {
        let url = format!("{}/runs", self.daemon.url());
        tokio::spawn(async move {
            let _ = reqwest::Client::new().post(url).json(&body).send().await;
        });
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let list = self.daemon.get_json("/runs").await;
            let runs = list["runs"].as_array().or(list.as_array());
            if let Some(id) = runs.and_then(|r| r.first()?["run_id"].as_str()) {
                return id.to_string();
            }
            assert!(Instant::now() < deadline, "no Run was created: {list}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Stop it as its process killed: its database closes first, so nothing it
    /// was doing writes there any more.
    async fn kill(self) {
        close(&self.daemon).await;
        self.control.runners.stop_all();
        drop(self.daemon);
        // What it held stays held, as in a process that is no more.
        std::mem::forget(self.reached);
        drop(self.runtime);
    }

    async fn completed(&self, run_id: &str) -> Value {
        let run = wait_for(
            &self.daemon,
            run_id,
            "the Run to end",
            Duration::from_secs(60),
            |r| r["status"] == "completed" || r["status"] == "failed",
        )
        .await;
        assert_eq!(run["status"], "completed", "{run:#}");
        run
    }

    async fn count(&self, run_id: &str, kind: &str) -> usize {
        let events = events(&self.daemon, run_id).await;
        events.iter().filter(|e| e["kind"] == kind).count()
    }

    /// The two nodes of `run_id` started once each, after the extension was
    /// told of the Run, with the data of its creation.
    async fn assert_told_then_started_once(&self, run_id: &str) {
        assert_eq!(self.count(run_id, "node_started").await, 2);
        let told = self.control.creation.creations();
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0]["id"], run_id);
        assert_eq!(told[0]["data"], json!({ "cle": "valeur" }));
        let timeline = self.control.creation.timeline();
        assert_eq!(timeline[0], format!("on_create {run_id}"), "{timeline:?}");
        assert!(
            timeline.contains(&format!("node_env {run_id}/a")),
            "{timeline:?}"
        );
    }
}

/// Close the database of `daemon`, or fail: never a test that hangs.
pub(crate) async fn close(daemon: &TestDaemon) {
    let closed = tokio::time::timeout(Duration::from_secs(30), daemon.close_db()).await;
    closed.expect("the database of the stopped daemon never closed");
}

async fn until(what: &str, mut holds: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !holds() {
        assert!(Instant::now() < deadline, "never happened: {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn a_run_cut_before_the_extensions_were_told_starts_with_the_next_daemon() {
    let instance = Instance::new();
    let run_id = instance.cut_at(At::Creation).await;

    let next = instance.boot(Boot::default());
    next.completed(&run_id).await;
    next.assert_told_then_started_once(&run_id).await;
    let run = run_state(&next.daemon, &run_id).await;
    assert_eq!(run["attributes"]["test/data.cle"], "valeur", "{run:#}");
}

#[tokio::test]
async fn a_run_cut_at_the_launch_of_its_first_node_starts_once() {
    let instance = Instance::new();
    let run_id = instance.cut_at(At::Launch).await;

    let next = instance.boot(Boot::default());
    next.completed(&run_id).await;
    // Told by the first daemon already: once more, as the log cannot say it.
    next.assert_told_then_started_once(&run_id).await;
}

/// A nested daemon cleans nothing, and runs no boot recovery: the creations
/// are finished there all the same.
#[tokio::test]
async fn a_nested_daemon_finishes_a_cut_creation_too() {
    let instance = Instance::new();
    let run_id = instance.cut_at(At::Creation).await;

    let next = instance.boot(Boot {
        nested: true,
        ..Boot::default()
    });
    next.completed(&run_id).await;
    next.assert_told_then_started_once(&run_id).await;
}

#[tokio::test]
async fn a_second_stop_during_the_resumption_starts_nothing_twice() {
    let instance = Instance::new();
    let run_id = instance.cut_at(At::Creation).await;
    for at in [At::Creation, At::Launch] {
        let again = instance.boot(Boot {
            hold: Some(at),
            ..Boot::default()
        });
        until("the resumption to be held", || {
            again.reached.load(Ordering::SeqCst)
        })
        .await;
        again.kill().await;
    }

    let next = instance.boot(Boot::default());
    next.completed(&run_id).await;
    next.assert_told_then_started_once(&run_id).await;
}

#[tokio::test]
async fn a_cut_run_paused_since_stays_paused() {
    let instance = Instance::new();
    let first = instance.boot(Boot {
        hold: Some(At::Creation),
        ..Boot::default()
    });
    let run_id = first.creating(instance.run_body()).await;
    let paused = reqwest::Client::new()
        .post(format!("{}/runs/{run_id}/commands", first.daemon.url()))
        .json(&json!({ "kind": "pause_run" }))
        .send()
        .await
        .unwrap();
    assert!(paused.status().is_success(), "{paused:?}");
    first.kill().await;

    let next = instance.boot(Boot::default());
    // Long enough for a resumption: the tests above start in less.
    tokio::time::sleep(Duration::from_secs(3)).await;
    let run = run_state(&next.daemon, &run_id).await;
    assert_eq!(run["status"], "paused", "{run:#}");
    assert_eq!(next.count(&run_id, "node_started").await, 0);
    assert_eq!(next.control.creation.creations().len(), 0);
}

#[tokio::test]
async fn a_cut_run_goes_to_the_runner_its_provider_names() {
    let instance = Instance::new();
    let run_id = instance.cut_at(At::Creation).await;

    let machine = tempfile::tempdir().unwrap();
    let next = instance.boot(Boot {
        runner: Some(machine.path().to_path_buf()),
        ..Boot::default()
    });
    let run = next.completed(&run_id).await;
    assert_eq!(run["runner"], RUNNER, "{run:#}");
    let asked = next.control.runners.requests();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(asked[0].run_id, run_id);
    assert!(!asked[0].waiting && !asked[0].sandboxed, "{asked:?}");
    next.control.runners.stop_all();
}

#[tokio::test]
async fn a_cut_run_without_a_place_waits_and_a_refused_one_says_why() {
    let instance = Instance::new();
    let run_id = instance.cut_at(At::Creation).await;

    let next = instance.boot(Boot {
        answer: Answer::Wait,
        ..Boot::default()
    });
    let waits = |run: &Value| run["status"] == "waiting_for_runner";
    let limit = Duration::from_secs(30);
    wait_for(&next.daemon, &run_id, "the Run to wait", limit, waits).await;
    assert_eq!(next.count(&run_id, "node_started").await, 0);
    // A place: it leaves like any waiting Run.
    next.control.runners.answer(Answer::Embedded);
    next.control.runners.place_freed();
    next.completed(&run_id).await;
    next.kill().await;

    let instance = Instance::new();
    let run_id = instance.cut_at(At::Creation).await;
    let next = instance.boot(Boot {
        answer: Answer::named("refuse", Some("no Runner for you"), Some("ask for one")),
        ..Boot::default()
    });
    let failed = |run: &Value| run["status"] == "failed";
    let run = wait_for(&next.daemon, &run_id, "the refusal", limit, failed).await;
    let reason = run["failure_reason"].as_str().unwrap();
    assert!(reason.contains("no Runner for you"), "{run:#}");
    assert_eq!(next.count(&run_id, "node_started").await, 0);
}

/// A `docker` whose container never ends to be made, or is made at once.
fn docker(dir: &Path, hangs: bool) -> String {
    use std::os::unix::fs::PermissionsExt;
    let (bin, log) = (dir.join("fake-docker"), dir.join("docker.log"));
    let create = if hangs { "exec sleep 600" } else { "exit 0" };
    let script = format!(
        "#!/usr/bin/env bash\n\
         echo \"$1\" >> '{}'\n\
         case \"$1\" in\n\
         container) printf '%s' 'Error: No such container' >&2; exit 1 ;;\n\
         create) {create} ;;\n\
         exec) if [ \"$2\" = -i ] && [ \"$3\" = -t ]; then exec sleep 300; fi; exit 0 ;;\n\
         *) exit 0 ;;\n\
         esac\n",
        log.display()
    );
    std::fs::write(&bin, script).unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin.to_string_lossy().into_owned()
}

/// Cut while its container is prepared, the container imposed by an extension
/// and the Run left on the embedded Runner: the next daemon prepares it again,
/// asks the provider nothing, and starts the node there.
#[tokio::test]
async fn a_run_cut_while_its_imposed_container_is_prepared_starts_in_it() {
    let instance = Instance::new();
    let (hanging, working) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let first = instance.boot(Boot {
        docker: Some(docker(hanging.path(), true)),
        ..Boot::default()
    });
    impose_the_sandbox(&first).await;
    let run_id = first.creating(instance.run_body()).await;
    let log = hanging.path().join("docker.log");
    until("the container to be made", || {
        std::fs::read_to_string(&log).is_ok_and(|l| l.contains("create"))
    })
    .await;
    first.kill().await;

    let machine = tempfile::tempdir().unwrap();
    let next = instance.boot(Boot {
        docker: Some(docker(working.path(), false)),
        runner: Some(machine.path().to_path_buf()),
        ..Boot::default()
    });
    let started = |run: &Value| run["nodes"]["a"]["status"] == "running";
    let limit = Duration::from_secs(30);
    let run = wait_for(&next.daemon, &run_id, "its first node", limit, started).await;
    assert_eq!(run["sandbox"], "full", "{run:#}");
    assert_eq!(run["sandbox_imposed_by"], json!(["Test extension"]));
    assert!(run["runner"].is_null(), "{run:#}");
    assert_eq!(next.count(&run_id, "node_started").await, 1);
    assert!(next.control.runners.requests().is_empty());
    assert!(next.control.creation.creations().is_empty(), "told already");
}

/// Cut before its Affectation was recorded, its container imposed: asked
/// again, it stays in it.
#[tokio::test]
async fn an_imposed_container_stays_imposed_when_the_affectation_is_asked_again() {
    let instance = Instance::new();
    let working = tempfile::tempdir().unwrap();
    let first = instance.boot(Boot {
        hold: Some(At::Creation),
        ..Boot::default()
    });
    impose_the_sandbox(&first).await;
    let run_id = instance.cut(first, instance.run_body()).await;

    // The floor is not posed again: what the creation froze stands.
    let machine = tempfile::tempdir().unwrap();
    let next = instance.boot(Boot {
        docker: Some(docker(working.path(), false)),
        runner: Some(machine.path().to_path_buf()),
        ..Boot::default()
    });
    let started = |run: &Value| run["nodes"]["a"]["status"] == "running";
    let limit = Duration::from_secs(30);
    let run = wait_for(&next.daemon, &run_id, "its first node", limit, started).await;
    assert_eq!(run["sandbox"], "full", "{run:#}");
    assert!(run["runner"].is_null(), "{run:#}");
    let asked = next.control.runners.requests();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(asked[0].sandboxed, "{asked:?}");
}

async fn impose_the_sandbox(on: &Booted) {
    let resp = reqwest::Client::new()
        .put(format!("{}/ext/test/sandbox-floor", on.daemon.url()))
        .json(&json!({ "floor": "sandboxed" }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
}

/// The container cannot be made: the Run fails as at any creation, saying so.
#[tokio::test]
async fn a_container_that_cannot_be_made_fails_the_run_with_its_reason() {
    let instance = Instance::new();
    let first = instance.boot(Boot {
        hold: Some(At::Creation),
        ..Boot::default()
    });
    let mut body = instance.run_body();
    body["sandbox"] = json!("minimal");
    let run_id = instance.cut(first, body).await;

    let next = instance.boot(Boot {
        docker: Some("/nonexistent/pdo-fake-docker-cut".into()),
        ..Boot::default()
    });
    let failed = |run: &Value| run["status"] == "failed";
    let limit = Duration::from_secs(30);
    let run = wait_for(&next.daemon, &run_id, "its failure", limit, failed).await;
    let reason = run["failure_reason"].as_str().unwrap();
    assert!(reason.contains("sandbox prep failed"), "{run:#}");
    assert_eq!(next.count(&run_id, "node_started").await, 0);
}

/// The process of an installed extension starts behind the daemon: the Run
/// waits for it, and the extension is told before the first node.
#[tokio::test(flavor = "multi_thread")]
async fn an_installed_extension_is_told_of_the_run_before_its_first_node() {
    ensure_pdo_on_path();
    let instance = Instance::new();
    let home = tempfile::tempdir().unwrap();
    let area = staging_area();
    let folder = stage(area.path(), "test", "test_extension", &[]);

    // The compiled extension comes first: the installed one is not told.
    let reached = Arc::new(AtomicBool::new(false));
    let holder = Holder {
        at: At::Creation,
        reached: Arc::downgrade(&reached),
    };
    let first = TestDaemon::spawn_at_in_home(instance.root(), home.path(), vec![Box::new(holder)])
        .await
        .unwrap();
    let (status, view) = install(&first, &folder).await;
    assert_eq!(status, 201, "{view}");
    let (url, body) = (format!("{}/runs", first.url()), instance.run_body());
    tokio::spawn(async move { reqwest::Client::new().post(url).json(&body).send().await });
    until("the creation to be held", || reached.load(Ordering::SeqCst)).await;
    let list = first.get_json("/runs").await;
    let runs = list["runs"].as_array().or(list.as_array()).unwrap();
    let run_id = runs[0]["run_id"].as_str().unwrap().to_string();
    close(&first).await;
    drop(first);

    let next = TestDaemon::spawn_at_in_home(instance.root(), home.path(), vec![])
        .await
        .unwrap();
    let ended = |run: &Value| run["status"] == "completed" || run["status"] == "failed";
    let limit = Duration::from_secs(60);
    let run = wait_for(&next, &run_id, "the Run to end", limit, ended).await;
    assert_eq!(run["status"], "completed", "{run:#}");
    let seen = next.get_json("/ext/test/creations").await;
    assert_eq!(seen["creations"][0]["id"], run_id, "{seen:#}");
    assert_eq!(seen["creations"][0]["data"], json!({ "cle": "valeur" }));
    let on_create = format!("on_create {run_id}");
    assert_eq!(seen["timeline"][0], on_create, "{seen:#}");
}
