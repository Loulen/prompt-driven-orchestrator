//! The git operations of a Run on a provided Runner ask the credentials of
//! its creator, in its Projet, once the daemon rebuilt what it knows of it: a
//! restart reading its `RunAssigned` or resuming its preparation, a Runner
//! back declaring its sessions. Never the local operator's, nor in no Projet.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use pdo_extension_api::{
    Actor, Assignment, AssignmentRequest, FrameLink, FrameSink, RunnerId, RunnerProvider,
};
use pdo_kernel::extension_host::{GitAddress, GitCredentials};
use pdo_run::application::retry_node::RetryNode;
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::RunStatus;
use pdo_runner::adapters::remote::{RemoteTimeouts, RemoteWiring};
use pdo_runner::application::registry::Declaration;
use pdo_runner::application::relay::{AgentApi, NetworkGit, RunOwner};
use pdo_runner::application::{BoxFuture, RunnerConnector, RunnerRegistry};
use pdo_runner::domain::contract::{AgentCall, AgentReply, DeclaredSession};

use crate::fakes::*;

pub(crate) const RUN: &str = "20261217-000001-abc0001";

/// A `NetworkGit` recording the owner of every credentials asked.
#[derive(Default)]
pub(crate) struct SeenOwners(Mutex<Vec<RunOwner>>);

impl NetworkGit for SeenOwners {
    fn credentials(
        &self,
        _: &str,
        _: &GitAddress,
        owner: &RunOwner,
        _clone: bool,
    ) -> GitCredentials {
        self.0.lock().unwrap().push(owner.clone());
        GitCredentials::daemon()
    }
}

/// A provider whose Runner `r1` cannot be reached: only what the daemon
/// knows of its Runs is at play.
struct Unreachable;

impl RunnerProvider for Unreachable {
    fn assign(&self, _request: &AssignmentRequest) -> Assignment {
        Assignment::Runner(RunnerId::new("r1"))
    }

    fn open_link(
        &self,
        _runner: &RunnerId,
        _inbound: Arc<dyn FrameSink>,
    ) -> Result<Box<dyn FrameLink>, String> {
        Err("unreachable".into())
    }
}

struct NoApi;

impl AgentApi for NoApi {
    fn call(&self, call: AgentCall) -> BoxFuture<'static, AgentReply> {
        Box::pin(async move {
            AgentReply {
                id: call.id,
                status: 503,
                headers: vec![],
                body: vec![],
            }
        })
    }
}

fn wiring(git: Arc<SeenOwners>) -> RemoteWiring {
    let local: Arc<dyn pdo_runner::Runner> = pdo_runner::adapters::embedded::testing::runner(
        Arc::new(pdo_runner::adapters::embedded::testing::FakeTmux::default()),
        Arc::new(pdo_runner::application::transport::Discard),
    );
    RemoteWiring {
        local,
        provider: Arc::new(Unreachable),
        api: Arc::new(NoApi),
        git,
        events: tokio::sync::mpsc::unbounded_channel().0,
        declared: tokio::sync::mpsc::unbounded_channel().0,
        runtime: tokio::runtime::Handle::current(),
        timeouts: RemoteTimeouts {
            heartbeat: Duration::from_millis(300),
            ..RemoteTimeouts::default()
        },
        daemon_port: 6172,
        drains: tokio::sync::mpsc::unbounded_channel().0,
    }
}

/// A world whose Runner `r1` is provided, its git credentials seen by
/// `seen`; the world's repository has an `origin`.
pub(crate) fn world_seeing(seen: &Arc<SeenOwners>) -> (World, RemoteWiring) {
    let wiring = wiring(seen.clone());
    let connector: Arc<dyn RunnerConnector> = Arc::new(wiring.clone());
    let registry = RunnerRegistry::new(
        wiring.local.clone(),
        Some(wiring.provider.clone()),
        Some(connector),
    );
    let w = world_on(registry);
    let git = |args: &[&str]| {
        let ok = std::process::Command::new("git")
            .args(args)
            .current_dir(w.repo.path())
            .status()
            .unwrap()
            .success();
        assert!(ok, "git {args:?}");
    };
    git(&["init", "-q"]);
    git(&["remote", "add", "origin", "/nowhere.git"]);
    (w, wiring)
}

fn alice() -> Actor {
    Actor::Identified {
        namespace: "iam".into(),
        id: "alice".into(),
    }
}

/// Alice, in the Projet `payments`.
fn alices() -> RunOwner {
    RunOwner {
        actor: Some(alice()),
        project: Some("payments".into()),
    }
}

/// The relay Run `RUN` of `owner`, as its `RunStarted` says it.
async fn started_run(w: &World, owner: RunOwner) {
    let mut started = serde_json::json!({ "created_by": owner.actor });
    if let Some(project) = owner.project {
        started["project_id"] = project.into();
    }
    seed_relay_with(w, RUN, started).await;
}

/// The relay Run `RUN`, created by `creator` in no Projet, assigned to `r1`.
pub(crate) async fn assigned_run(w: &World, creator: Option<Actor>) {
    let owner = RunOwner {
        actor: creator,
        project: None,
    };
    assigned_run_of(w, owner).await;
}

/// The relay Run `RUN` of `owner`, assigned to `r1`.
async fn assigned_run_of(w: &World, owner: RunOwner) {
    started_run(w, owner).await;
    let mut assigned = event(RUN, EventKind::RunAssigned, None);
    assigned.payload = Some(serde_json::json!({
        "runner": "r1",
        "workspace_root": format!("/runner/{RUN}"),
    }));
    w.runs.append_event().execute(&assigned).await.unwrap();
}

/// The owner the next fetch of the Run's mirror asks credentials for.
fn fetch_owner(seen: &SeenOwners, fetch: impl FnOnce()) -> Option<RunOwner> {
    seen.0.lock().unwrap().clear();
    fetch();
    seen.0.lock().unwrap().last().cloned()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restart_restores_the_run_with_its_creator_and_its_project() {
    let seen = Arc::new(SeenOwners::default());
    let (w, _) = world_seeing(&seen);
    assigned_run_of(&w, alices()).await;

    w.runs.load_assignments().await.unwrap();

    assert_eq!(state(&w, RUN).created_by, Some(alice()));
    let owner = fetch_owner(&seen, || {
        let _ = w.runs.runners().reset_mirror(RUN, w.repo.path());
    });
    assert_eq!(owner, Some(alices()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restart_restores_a_run_without_creator_to_the_local_operator() {
    let seen = Arc::new(SeenOwners::default());
    let (w, _) = world_seeing(&seen);
    assigned_run(&w, None).await;

    w.runs.load_assignments().await.unwrap();

    let owner = fetch_owner(&seen, || {
        let _ = w.runs.runners().reset_mirror(RUN, w.repo.path());
    });
    assert_eq!(owner, Some(RunOwner::default()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restart_restores_a_run_in_no_project_to_its_creator_alone() {
    let seen = Arc::new(SeenOwners::default());
    let (w, _) = world_seeing(&seen);
    assigned_run(&w, Some(alice())).await;

    w.runs.load_assignments().await.unwrap();

    let owner = fetch_owner(&seen, || {
        let _ = w.runs.runners().reset_mirror(RUN, w.repo.path());
    });
    let expected = RunOwner {
        actor: Some(alice()),
        project: None,
    };
    assert_eq!(owner, Some(expected));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restart_during_the_preparation_resumes_it_for_its_creator_in_its_project() {
    let seen = Arc::new(SeenOwners::default());
    let (w, _) = world_seeing(&seen);
    started_run(&w, alices()).await;
    let mut preparing = event(RUN, EventKind::RunPreparing, None);
    preparing.payload = Some(serde_json::json!({
        "runner": "r1",
        "runner_name": "Box 1",
        "phase": "cloning",
    }));
    w.runs.append_event().execute(&preparing).await.unwrap();

    w.runs.resume_preparing_runs().await;

    // The push of its branch, the first thing the preparation asks.
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while seen.0.lock().unwrap().is_empty() {
        assert!(std::time::Instant::now() < deadline, "nothing was asked");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let owners = seen.0.lock().unwrap().clone();
    assert!(owners.iter().all(|owner| *owner == alices()), "{owners:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_runner_back_reattaching_a_run_restores_it_with_its_creator_and_its_project() {
    let seen = Arc::new(SeenOwners::default());
    let (w, wiring) = world_seeing(&seen);
    assigned_run_of(&w, alices()).await;
    w.runs
        .append_event()
        .execute(&event(RUN, EventKind::NodeStarted, Some("worker")))
        .await
        .unwrap();
    let r1 = RunnerId::new("r1");
    w.runs.runners().record(RUN, Some(r1.clone()));
    w.runs.runner_lost(&r1, "gone").await;

    // The Runner back, fresh: it knows nothing of the Run yet.
    let on = wiring.connect(&r1);
    w.runs
        .rule_on_declaration(Declaration {
            runner: r1,
            sessions: vec![DeclaredSession {
                session: format!("pdo-{RUN}-worker-iter-1"),
                run_id: RUN.into(),
                node_id: "worker".into(),
                iter: 1,
                attempt: Some(1),
            }],
            on: on.clone(),
        })
        .await;

    let owner = fetch_owner(&seen, || {
        let _ = on.reset_mirror(RUN, w.repo.path());
    });
    assert_eq!(owner, Some(alices()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_retry_that_cannot_move_an_ended_run_off_its_lost_runner_leaves_it_ended() {
    let (w, _) = world_seeing(&Arc::new(SeenOwners::default()));
    assigned_run(&w, Some(alice())).await;
    let r1 = RunnerId::new("r1");
    w.runs.runners().record(RUN, Some(r1.clone()));
    w.runs.runner_lost(&r1, "gone").await;
    w.runs
        .append_event()
        .execute(&event(RUN, EventKind::RunHalted, None))
        .await
        .unwrap();
    let before = kinds(&w, RUN);

    // Its mirror cannot be reset: its `origin` does not exist.
    let retry = RetryNode {
        run_id: RUN.into(),
        node_id: "worker".into(),
        iter: None,
    };
    let response = w.runs.retry_node(&Actor::LocalOperator, retry).await;

    assert_eq!(response.status(), 409);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let body = String::from_utf8_lossy(&body);
    assert!(body.contains("the mirror could not be reset"), "{body}");
    assert_eq!(kinds(&w, RUN), before, "a refused retry wrote nothing");
    assert_eq!(state(&w, RUN).status, RunStatus::Halted);
}
