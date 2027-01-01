//! The Sessions hébergées (ADR-0092): each gesture asks its Operation, then
//! reaches the Run that executes the session; the records a daemon before the
//! Runs de session left stay readable and are watched to their end.

use std::path::Path;
use std::sync::Arc;

use pdo_extension_api::{
    EndReason, HostedConfig, HostedFolder, HostedRefusal, HostedSessionChanged, HostedState,
    OpenSession,
};
use pdo_kernel::{Actor, ResourceKind, Verb};
use pdo_session::application::declared_wait::{LiftWait, TypedInput};
use pdo_session::application::hosted::{
    Hosted, HostedByIdError, HostedPorts, HostedStore, HostedWaitError, HostedZoomError,
};
use pdo_session::application::session_ledger::SessionLedger;
use pdo_session::application::sweep::{ReaperGauge, SweepOrphans};
use pdo_session::domain::hosted::HostedRecord;
use pdo_session::domain::reaper::SweepTtls;

use crate::fake_runs::FakeRuns;
use crate::fakes::{FakeTmux, Host, HostedRecords, Owners, Waits};

const EXT: &str = "fake";

struct World {
    hosted: Arc<Hosted>,
    typed: Arc<TypedInput>,
    tmux: Arc<FakeTmux>,
    host: Arc<Host>,
    ledger: Arc<SessionLedger>,
    store: Arc<HostedRecords>,
    runs: Arc<FakeRuns>,
}

impl World {
    fn new() -> Self {
        Self::with(Host::allowing())
    }

    fn with(host: Arc<Host>) -> Self {
        Self::over(Arc::default(), Arc::default(), host)
    }

    fn over(store: Arc<HostedRecords>, tmux: Arc<FakeTmux>, host: Arc<Host>) -> Self {
        let ledger = Arc::new(SessionLedger::new(tmux.clone(), host.clone()));
        let typed = Arc::new(TypedInput::default());
        let runs = FakeRuns::over(tmux.clone());
        let hosted = Arc::new(Hosted::new(
            HostedPorts {
                store: store.clone(),
                runs: runs.clone(),
            },
            tmux.clone(),
            host.clone(),
            ledger.clone(),
            Arc::new(Waits::default()),
            typed.clone(),
        ));
        let _ = runs.registry.set(hosted.registry().clone());
        Self {
            hosted,
            typed,
            tmux,
            host,
            ledger,
            store,
            runs,
        }
    }

    /// A daemon that starts on `records`, left by one before the Runs de
    /// session, the process of each of `alive` still there.
    fn started_on(records: Vec<HostedRecord>, alive: &[&str]) -> Self {
        let store = HostedRecords::default();
        *store.records.lock().unwrap() = records;
        let tmux = FakeTmux::default();
        for id in alive {
            let mut sessions = tmux.sessions.lock().unwrap();
            sessions.insert(id.to_string(), String::new());
        }
        Self::over(Arc::new(store), Arc::new(tmux), Host::allowing())
    }

    /// The Terminals' Enter rule over these Sessions hébergées.
    fn lift(&self) -> LiftWait {
        LiftWait::new(
            Arc::new(Waits::default()),
            self.typed.clone(),
            self.host.clone(),
        )
        .with_hosted(self.hosted.clone())
    }

    /// Open `open`, in a Run.
    async fn opened(&self, open: OpenSession) -> pdo_extension_api::HostedSession {
        self.hosted.open(EXT, &alice(), open).await.unwrap()
    }

    fn session(&self, key: &str) -> pdo_extension_api::HostedSession {
        self.hosted.registry().find(EXT, key).unwrap().session
    }

    fn changes(&self) -> Vec<(HostedState, Option<EndReason>)> {
        self.host
            .events()
            .iter()
            .filter_map(|(_, event)| HostedSessionChanged::from_event(event))
            .map(|change| (change.session.state, change.session.end_reason))
            .collect()
    }
}

fn alice() -> Actor {
    Actor::Identified {
        namespace: "test".into(),
        id: "alice".into(),
    }
}

fn bob() -> Actor {
    Actor::Identified {
        namespace: "test".into(),
        id: "bob".into(),
    }
}

/// The running session `key` of a daemon before the Runs de session.
fn legacy(extension: &str, open: OpenSession) -> HostedRecord {
    let id = format!("pdo-hosted-{}", open.key);
    let mut record = HostedRecord::opening(&id, extension, &open, Path::new("/home/me"), "t");
    record.opened_by(&alice(), "t");
    record.run("t");
    record
}

/// The same, ended.
fn legacy_ended(open: OpenSession) -> HostedRecord {
    let mut record = legacy(EXT, open);
    record.end(EndReason::Exited, "t");
    record
}

#[tokio::test]
async fn a_session_opens_as_a_run_once_its_operation_is_allowed_in_its_projet() {
    let w = World::new();
    let open = OpenSession::agent("n1")
        .in_project("p1")
        .with_config(HostedConfig::default().with_prompt("Bonjour"));
    let session = w.opened(open).await;

    assert_eq!(session.state, HostedState::Running);
    assert_eq!(
        (session.key.as_str(), session.extension.as_str()),
        ("n1", EXT)
    );
    assert_eq!(session.started_by, Some(alice()));
    let run_id = session.run_id.clone().unwrap();
    assert_eq!(w.runs.gestures(), [format!("open {run_id}")]);
    let asked = w.host.asked();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].resource, ResourceKind::Session);
    assert_eq!(asked[0].verb, Verb::Action("open".into()));
    assert_eq!(asked[0].projects, ["p1"]);
    assert_eq!(
        w.changes(),
        [(HostedState::Starting, None), (HostedState::Running, None)]
    );
    assert!(
        w.host
            .events()
            .iter()
            .filter(|(_, e)| e["type"] == "hosted_session_changed")
            .all(|(on_bus, _)| *on_bus),
        "the changes ride the bus, hence /ws"
    );
    assert!(w.store.load().is_empty(), "its Run keeps it, nothing else");
    assert_eq!(w.hosted.registry().list(EXT), vec![session]);
}

#[tokio::test]
async fn a_shell_a_blank_key_and_a_taken_key_open_nothing() {
    let w = World::new();
    w.opened(OpenSession::agent("s")).await;
    for (open, status, words) in [
        (OpenSession::shell("sh"), 400, "a shell is no longer opened"),
        (OpenSession::agent(" "), 400, "needs a key"),
        (OpenSession::agent("s"), 409, "exists already"),
    ] {
        let refused = w.hosted.open(EXT, &alice(), open).await.unwrap_err();
        assert_eq!(refused.status, status, "{refused}");
        assert!(refused.message.contains(words), "{refused}");
    }
    assert_eq!(w.runs.gestures().len(), 1);
    let me = alice();
    let other = w.hosted.open("other", &me, OpenSession::agent("s"));
    assert!(other.await.is_ok(), "a key is the extension's own");
}

#[tokio::test]
async fn a_refused_open_opens_nothing() {
    let w = World::with(Host::refusing());
    let refused = w.hosted.open(EXT, &alice(), OpenSession::agent("s")).await;
    let refused = refused.unwrap_err();
    assert_eq!(refused.status, 403);
    assert!(refused.message.contains("admins only"), "{refused}");
    assert!(w.runs.gestures().is_empty());
    assert!(w.hosted.registry().all().is_empty());
    assert!(w.host.events().is_empty());
}

#[tokio::test]
async fn a_run_that_is_not_created_says_why_and_leaves_the_key_free() {
    let w = World::new();
    *w.runs.refuse_next.lock().unwrap() = Some(HostedRefusal::new(409, "a floor is imposed"));
    let open = || OpenSession::agent("s").in_folder(HostedFolder::Path { path: "/w".into() });
    let refused = w.hosted.open(EXT, &alice(), open()).await.unwrap_err();
    assert_eq!(
        (refused.status, refused.message.as_str()),
        (409, "a floor is imposed")
    );
    assert_eq!(w.opened(open()).await.state, HostedState::Running);

    assert_eq!(w.hosted.path_refused(), None);
    *w.runs.path_refused.lock().unwrap() = Some("a floor is imposed".into());
    assert_eq!(
        w.hosted.path_refused().as_deref(),
        Some("a floor is imposed")
    );
}

#[tokio::test]
async fn a_session_without_a_place_waits_and_says_why() {
    let w = World::new();
    *w.runs.full.lock().unwrap() = true;
    let session = w.opened(OpenSession::agent("a")).await;
    assert_eq!(session.state, HostedState::Starting);
    assert_eq!(session.waiting.unwrap().reason, "The machine is full");
    assert!(
        w.hosted.reconcile().is_empty(),
        "without a process yet, it is not gone"
    );
}

#[tokio::test]
async fn terminate_reaches_its_run_and_keeps_its_record() {
    let w = World::new();
    let session = w.opened(OpenSession::agent("s").in_project("p1")).await;
    let run_id = session.run_id.clone().unwrap();
    let ended = w.hosted.terminate(EXT, &alice(), "s").await.unwrap();
    assert_eq!(ended.end_reason, Some(EndReason::Terminated));
    assert_eq!(w.runs.gestures()[1], format!("terminate {run_id}"));
    let terminate = w.host.asked().last().unwrap().clone();
    assert_eq!(terminate.verb, Verb::Action("terminate".into()));
    assert_eq!(terminate.target.as_deref(), Some(session.id.as_str()));
    assert_eq!(terminate.projects, ["p1"]);
    assert_eq!(w.session("s"), ended);

    let again = w.hosted.terminate(EXT, &alice(), "s").await.unwrap();
    assert_eq!(again, ended, "an ended session is answered as it is");
    assert_eq!(w.runs.gestures().len(), 2);
    let never = w.hosted.terminate(EXT, &alice(), "never").await;
    assert_eq!(never.unwrap_err().status, 404);
}

#[tokio::test]
async fn a_refused_gesture_never_reaches_the_run() {
    let refused = [
        "terminate",
        "relaunch",
        "configure",
        "type",
        "zoom",
        "forget",
    ]
    .map(|action| Verb::Action(action.into()));
    let w = World::with(Host::refusing_verbs(&refused));
    let id = w.opened(OpenSession::agent("s")).await.id;
    let (h, me) = (&w.hosted, alice());
    let config = HostedConfig::default();
    for refusal in [
        h.terminate(EXT, &me, "s").await.unwrap_err(),
        h.relaunch(EXT, &me, "s").await.unwrap_err(),
        h.configure(EXT, &me, "s", config).await.unwrap_err(),
        h.type_text(EXT, &me, "s", "rm -rf").await.unwrap_err(),
        h.zoom(EXT, &me, "s", 150).await.unwrap_err(),
        h.forget(EXT, &me, "s").await.unwrap_err(),
    ] {
        assert_eq!(refusal.status, 403, "{refusal}");
    }
    assert_eq!(w.runs.gestures().len(), 1, "only its opening");
    assert!(w.tmux.has(&id));
    assert!(w.tmux.pasted_without_enter.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_run_of_a_session_whose_process_is_gone_is_told() {
    let w = World::new();
    let session = w.opened(OpenSession::agent("a")).await;
    assert!(w.hosted.reconcile().is_empty(), "alive: nothing changes");
    w.tmux.sessions.lock().unwrap().remove(&session.id);
    assert_eq!(w.hosted.reconcile(), [session.run_id.unwrap()]);
    assert_eq!(
        w.session("a").state,
        HostedState::Running,
        "its Run ends it, not the watch"
    );
}

#[tokio::test]
async fn a_relaunch_reaches_the_run_of_an_ended_session_only() {
    let w = World::new();
    let session = w.opened(OpenSession::agent("a").in_project("p1")).await;
    let run_id = session.run_id.clone().unwrap();
    let live = w.hosted.relaunch(EXT, &bob(), "a").await.unwrap_err();
    assert_eq!(live.status, 409);
    assert!(live.message.contains("not ended"), "{live}");
    let never = w.hosted.relaunch(EXT, &bob(), "never").await;
    assert_eq!(never.unwrap_err().status, 404);

    w.hosted.terminate(EXT, &alice(), "a").await.unwrap();
    let again = w.hosted.relaunch(EXT, &bob(), "a").await.unwrap();
    assert_eq!(again.id, session.id, "the same session");
    assert_eq!(again.state, HostedState::Running);
    assert_eq!(again.started_by, Some(bob()));
    assert_eq!(
        w.runs.gestures().last().unwrap(),
        &format!("relaunch {run_id}")
    );
    let relaunch = w.host.asked().last().unwrap().clone();
    assert_eq!(relaunch.verb, Verb::Action("relaunch".into()));
    assert_eq!(relaunch.projects, ["p1"]);
}

#[tokio::test]
async fn a_session_set_aside_is_resumed_with_an_answer_or_without_and_typed_in_by_nobody() {
    let w = World::new();
    let session = w.opened(OpenSession::agent("a").in_project("p1")).await;
    let run_id = session.run_id.clone().unwrap();
    let not_aside = w.hosted.resume_aside(EXT, &bob(), "a", None).await;
    assert_eq!(not_aside.unwrap_err().status, 409);
    let never = w.hosted.resume_aside(EXT, &bob(), "never", None).await;
    assert_eq!(never.unwrap_err().status, 404);

    w.runs.set_aside(&run_id);
    assert!(w.hosted.reconcile().is_empty(), "no process is missed");
    let typed = w.hosted.type_text(EXT, &bob(), "a", "blue").await;
    let typed = typed.unwrap_err();
    assert_eq!(typed.status, 409);
    assert!(typed.message.contains("set aside"), "{typed}");
    let relaunched = w.hosted.relaunch(EXT, &bob(), "a").await;
    assert_eq!(relaunched.unwrap_err().status, 409, "it is not over");
    let long = "x".repeat(pdo_session::application::reply::REPLY_MAX_BYTES + 1);
    let long = w.hosted.resume_aside(EXT, &bob(), "a", Some(&long)).await;
    assert_eq!(long.unwrap_err().status, 400);

    let back = w.hosted.resume_aside(EXT, &bob(), "a", Some("blue")).await;
    assert_eq!(back.unwrap().state, HostedState::Running);
    let resume = w.host.asked().last().unwrap().clone();
    assert_eq!(resume.verb, Verb::Action("resume".into()));
    assert_eq!(resume.projects, ["p1"]);
    assert_eq!(resume.target.as_deref(), Some(session.id.as_str()));
    w.runs.set_aside(&run_id);
    let blank = w.hosted.resume_aside(EXT, &bob(), "a", Some(" ")).await;
    assert!(blank.is_ok(), "{blank:?}");
    assert_eq!(
        w.runs.gestures()[1..],
        [
            format!("set_aside {run_id}"),
            format!("resume `blue` {run_id}"),
            format!("set_aside {run_id}"),
            format!("resume {run_id}"),
        ]
    );
}

#[tokio::test]
async fn a_configuration_reaches_the_run_unless_its_harness_is_unknown() {
    let w = World::new();
    w.opened(OpenSession::agent("a")).await;
    let unknown = HostedConfig::default().on_harness("nope");
    let refused = w.hosted.configure(EXT, &alice(), "a", unknown).await;
    let refused = refused.unwrap_err();
    assert_eq!(refused.status, 400, "{refused}");
    assert!(
        refused.message.contains("unknown harness `nope`"),
        "{refused}"
    );
    assert_eq!(w.session("a").config, HostedConfig::default());

    let config = HostedConfig::default()
        .on_harness("claude")
        .with_model("opus");
    let configured = w.hosted.configure(EXT, &alice(), "a", config.clone()).await;
    let configured = configured.unwrap();
    assert_eq!(configured.config, config);
    assert_eq!(configured.state, HostedState::Running, "still running");
    let asked = w.host.asked().last().unwrap().clone();
    assert_eq!(asked.verb, Verb::Action("configure".into()));
}

#[tokio::test]
async fn a_text_is_laid_in_the_input_without_enter_and_the_gesture_is_an_operation() {
    let w = World::new();
    let session = w
        .hosted
        .open(EXT, &alice(), OpenSession::agent("a").in_project("p1"))
        .await
        .unwrap();
    let answered = w
        .hosted
        .type_text(EXT, &alice(), "a", "bonjour")
        .await
        .unwrap();
    assert_eq!(answered.id, session.id);
    assert_eq!(
        *w.tmux.pasted_without_enter.lock().unwrap(),
        [(session.id.clone(), "bonjour".to_string())]
    );
    assert!(w.tmux.typed.lock().unwrap().is_empty(), "no Enter");
    let typed = w.host.asked().last().unwrap().clone();
    assert_eq!(typed.verb, Verb::Action("type".into()));
    assert_eq!(typed.projects, ["p1"]);

    assert_eq!(
        w.hosted
            .type_text(EXT, &alice(), "a", "")
            .await
            .unwrap_err()
            .status,
        400
    );
    *w.tmux.refuse_paste.lock().unwrap() = true;
    assert_eq!(
        w.hosted
            .type_text(EXT, &alice(), "a", "x")
            .await
            .unwrap_err()
            .status,
        409
    );
    w.hosted.terminate(EXT, &alice(), "a").await.unwrap();
    let refused = w
        .hosted
        .type_text(EXT, &alice(), "a", "x")
        .await
        .unwrap_err();
    assert_eq!(refused.status, 409);
    assert!(refused.message.contains("not running"), "{refused}");
}

#[tokio::test]
async fn the_artefacts_live_are_listed_read_published_kept_and_forgotten() {
    let w = World::new();
    let session = w
        .hosted
        .open(EXT, &alice(), OpenSession::agent("a"))
        .await
        .unwrap();
    let run_id = session.run_id.clone().unwrap();
    let live = w.runs.live_dir(&run_id);
    assert!(w.hosted.live_artifacts(EXT, "a").unwrap().is_empty());
    assert_eq!(
        w.hosted.live_artifacts(EXT, "never").unwrap_err().status,
        404,
        "a key it never gave is not an empty list"
    );

    std::fs::create_dir_all(live.join("notes")).unwrap();
    std::fs::write(live.join("notes/plan.md"), "# Plan").unwrap();
    std::fs::write(live.join("progress.md"), "50 %").unwrap();
    w.hosted.reconcile();
    let listed = w.hosted.live_artifacts(EXT, "a").unwrap();
    let paths: Vec<&str> = listed.iter().map(|a| a.path.as_str()).collect();
    assert_eq!(paths, ["notes/plan.md", "progress.md"]);
    assert_eq!(listed[1].size, 4);
    assert_eq!(
        w.hosted.live_artifact(EXT, "a", "notes/plan.md").unwrap(),
        b"# Plan"
    );
    let published = |w: &World| {
        w.host
            .events()
            .into_iter()
            .filter(|(_, e)| e["type"] == "hosted_live_artifacts_changed")
            .collect::<Vec<_>>()
    };
    let events = published(&w);
    assert_eq!(events.len(), 1);
    assert!(events[0].0, "on the bus, hence /ws");
    assert_eq!(events[0].1["key"], "a");
    assert_eq!(events[0].1["artifacts"][0]["path"], "notes/plan.md");
    w.hosted.reconcile();
    assert_eq!(published(&w).len(), 1, "nothing changed, nothing published");
    std::fs::write(live.join("progress.md"), "100 %").unwrap();
    w.hosted.reconcile();
    assert_eq!(published(&w).len(), 2);

    for bad in ["../session.json", "/etc/passwd"] {
        assert_eq!(
            w.hosted.live_artifact(EXT, "a", bad).unwrap_err().status,
            400,
            "{bad}"
        );
    }
    assert_eq!(
        w.hosted
            .live_artifact(EXT, "a", "nope.md")
            .unwrap_err()
            .status,
        404
    );
    assert_eq!(
        w.hosted
            .live_artifact(EXT, "never", "a")
            .unwrap_err()
            .status,
        404
    );

    w.hosted.terminate(EXT, &alice(), "a").await.unwrap();
    w.hosted.relaunch(EXT, &alice(), "a").await.unwrap();
    assert_eq!(
        w.hosted.live_artifacts(EXT, "a").unwrap().len(),
        2,
        "kept across a relaunch"
    );

    let refused = w.hosted.forget(EXT, &alice(), "a").await.unwrap_err();
    assert_eq!(refused.status, 409, "a live session is not forgotten");
    w.hosted.terminate(EXT, &alice(), "a").await.unwrap();
    *w.runs.refuse_next.lock().unwrap() = Some(HostedRefusal::new(409, "relaunched since"));
    let kept = w.hosted.forget(EXT, &alice(), "a").await.unwrap_err();
    assert_eq!(kept.message, "relaunched since");
    assert_eq!(w.session("a").id, session.id, "its Run stays, so does it");
    let forgotten = w.hosted.forget(EXT, &alice(), "a").await.unwrap();
    assert_eq!(forgotten.id, session.id);
    assert_eq!(
        w.host.asked().last().unwrap().verb,
        Verb::Action("forget".into())
    );
    assert!(w.hosted.registry().find(EXT, "a").is_none());
    assert_eq!(
        w.runs.gestures().last().unwrap(),
        &format!("forget {run_id}"),
        "its Run is erased"
    );
    assert_eq!(w.hosted.live_artifacts(EXT, "a").unwrap_err().status, 404);
    assert!(w
        .host
        .events()
        .iter()
        .any(|(_, e)| e["type"] == "hosted_session_forgotten" && e["session"]["key"] == "a"));
    assert_eq!(
        w.hosted
            .forget(EXT, &alice(), "a")
            .await
            .unwrap_err()
            .status,
        404
    );
    let reopened = w.hosted.open(EXT, &alice(), OpenSession::agent("a")).await;
    assert!(reopened.is_ok(), "its key is free again");
}

#[tokio::test]
async fn a_wait_of_a_session_without_a_run_is_published_and_lifted_by_an_enter_after_typing() {
    let session = legacy(EXT, OpenSession::agent("a").in_project("p1")).session;
    let w = World::started_on(
        vec![legacy(EXT, OpenSession::agent("a").in_project("p1"))],
        &[&session.id],
    );
    let declared = w
        .hosted
        .declare_wait(&alice(), &session.id, Some("Which DB?"))
        .await
        .unwrap();
    assert_eq!(
        declared,
        pdo_session::domain::declared_wait::DeclareOutcome::Declared
    );
    let record = w.hosted.registry().find(EXT, "a").unwrap().session;
    assert_eq!(record.state, HostedState::AwaitingUser);
    assert_eq!(record.wait_message.as_deref(), Some("Which DB?"));
    assert_eq!(w.changes().last().unwrap().0, HostedState::AwaitingUser);
    let asked = w.host.asked().last().unwrap().clone();
    assert_eq!(asked.verb, Verb::Action("wait_user".into()));
    assert_eq!(asked.projects, ["p1"]);
    assert_eq!(
        w.hosted
            .declare_wait(&alice(), &session.id, Some("Which DB?"))
            .await
            .unwrap(),
        pdo_session::domain::declared_wait::DeclareOutcome::Noop
    );

    let lift = w.lift();
    lift.note_input(&bob(), &session.id, b"\r").await;
    assert_eq!(
        w.hosted.registry().find(EXT, "a").unwrap().session.state,
        HostedState::AwaitingUser,
        "a bare Enter types nothing"
    );
    lift.note_input(&bob(), &session.id, b"postgres").await;
    lift.note_input(&bob(), &session.id, b"\r").await;
    let record = w.hosted.registry().find(EXT, "a").unwrap().session;
    assert_eq!(record.state, HostedState::Running);
    assert_eq!(record.wait_message, None);
    assert_eq!(w.changes().last().unwrap().0, HostedState::Running);
    assert_eq!(
        w.host.asked().last().unwrap().verb,
        Verb::Action("resume".into())
    );

    // A text laid by the extension counts as typed: its Enter lifts.
    w.hosted
        .declare_wait(&alice(), &session.id, None)
        .await
        .unwrap();
    w.hosted.type_text(EXT, &alice(), "a", "oui").await.unwrap();
    lift.note_input(&bob(), &session.id, b"\r").await;
    assert_eq!(
        w.hosted.registry().find(EXT, "a").unwrap().session.state,
        HostedState::Running
    );
}

#[tokio::test]
async fn a_wait_needs_a_running_hosted_session() {
    let gone = legacy(EXT, OpenSession::agent("gone"));
    let ended = legacy_ended(OpenSession::agent("ended"));
    let w = World::started_on(vec![gone.clone(), ended.clone()], &[ended.id()]);
    for (id, why) in [
        ("pdo-hosted-nobody", HostedWaitError::NotFound),
        (gone.id(), HostedWaitError::NotRunning),
        (ended.id(), HostedWaitError::NotRunning),
    ] {
        let refused = w.hosted.declare_wait(&alice(), id, None).await;
        assert_eq!(refused.unwrap_err(), why, "{id}");
    }
    let w = World::with(Host::refusing());
    let me = alice();
    let refused = w.hosted.declare_wait(&me, "pdo-hosted-nobody", None);
    let refused = refused.await.unwrap_err();
    assert!(
        matches!(refused, HostedWaitError::Refused(_)),
        "{refused:?}"
    );
}

#[tokio::test]
async fn a_daemon_takes_back_the_sessions_of_one_before_the_runs_de_session() {
    let alive = legacy(EXT, OpenSession::agent("alive"));
    let mut waits = legacy(EXT, OpenSession::agent("waits"));
    waits.await_user(Some("?".into()), "t");
    let gone = legacy(EXT, OpenSession::shell("gone"));
    let orphan = legacy("uninstalled", OpenSession::agent("orphan"));
    let records = vec![alive.clone(), waits.clone(), gone, orphan.clone()];
    let w = World::started_on(records, &[alive.id(), waits.id(), orphan.id()]);
    assert_eq!(w.ledger.hosted_live(), 4, "counted as soon as loaded");
    w.hosted.restore();

    assert_eq!(w.session("alive").state, HostedState::Running);
    assert_eq!(w.session("alive").started_by, Some(alice()));
    assert_eq!(w.ledger.started_by(alive.id()), Some(alice()));
    assert_eq!(w.session("waits").state, HostedState::AwaitingUser);
    assert_eq!(w.session("gone").end_reason, Some(EndReason::Exited));
    let of_absent = w.hosted.registry().find("uninstalled", "orphan").unwrap();
    assert_eq!(of_absent.session.end_reason, Some(EndReason::Terminated));
    assert!(!w.tmux.has(orphan.id()), "its process is killed");
    assert_eq!(w.ledger.hosted_live(), 2);
}

#[tokio::test]
async fn a_session_without_a_run_ends_once_and_gives_its_place_back() {
    let exits = legacy(EXT, OpenSession::agent("exits"));
    let stopped = legacy(EXT, OpenSession::agent("stopped"));
    let ids = [exits.id().to_string(), stopped.id().to_string()];
    let w = World::started_on(vec![exits, stopped], &[&ids[0], &ids[1]]);
    let ended = w.hosted.terminate(EXT, &alice(), "stopped").await.unwrap();
    assert_eq!(ended.end_reason, Some(EndReason::Terminated));
    assert!(!w.tmux.has(&ids[1]));
    assert_eq!(*w.runs.freed.lock().unwrap(), 1);

    w.tmux.sessions.lock().unwrap().remove(&ids[0]);
    assert!(w.hosted.reconcile().is_empty(), "no Run is told");
    assert_eq!(w.session("exits").end_reason, Some(EndReason::Exited));
    w.hosted.reconcile();
    let again = w.hosted.terminate(EXT, &alice(), "exits").await.unwrap();
    assert_eq!(
        again.end_reason,
        Some(EndReason::Exited),
        "it keeps its reason"
    );
    assert_eq!(*w.runs.freed.lock().unwrap(), 2, "once each");
}

#[tokio::test]
async fn a_session_without_a_run_relaunches_as_a_run_under_its_key() {
    let open = OpenSession::agent("a")
        .in_project("p1")
        .with_config(HostedConfig::default().with_model("opus"));
    let mut record = legacy_ended(open);
    record.zoom(150, "t").unwrap();
    let old = record.id().to_string();
    let shell = legacy_ended(OpenSession::shell("sh"));
    let w = World::started_on(vec![record, shell], &[]);

    *w.runs.refuse_next.lock().unwrap() = Some(HostedRefusal::new(409, "no"));
    let refused = w.hosted.relaunch(EXT, &bob(), "a").await.unwrap_err();
    assert_eq!(refused.message, "no");
    assert_eq!(w.session("a").id, old, "it stays as it was");

    let taken = w.hosted.relaunch(EXT, &bob(), "a").await.unwrap();
    assert_ne!(taken.id, old);
    assert!(taken.run_id.is_some());
    assert_eq!(taken.state, HostedState::Running);
    assert_eq!(taken.started_by, Some(bob()));
    assert_eq!(taken.config.model.as_deref(), Some("opus"));
    assert_eq!(taken.project.as_deref(), Some("p1"));
    assert_eq!(taken.terminal_zoom, 150);
    assert!(w.hosted.registry().by_id(&old).is_none());
    assert_eq!(w.store.load().len(), 1, "only the shell is left");

    let refused = w.hosted.relaunch(EXT, &bob(), "sh").await.unwrap_err();
    assert_eq!(refused.status, 400, "{refused}");
    assert!(refused.message.contains("shell"), "{refused}");
}

#[tokio::test]
async fn the_sweep_keeps_a_recorded_session_and_kills_any_other_of_the_prefix() {
    let live = legacy(EXT, OpenSession::agent("live"));
    let ended = legacy_ended(OpenSession::agent("ended"));
    let w = World::started_on(vec![live.clone(), ended.clone()], &[live.id()]);
    // Still in tmux though ended, and one nobody recorded.
    for name in [ended.id(), "pdo-hosted-stray"] {
        w.tmux
            .sessions
            .lock()
            .unwrap()
            .insert(name.to_string(), String::new());
    }
    let sweep = SweepOrphans::new(
        w.tmux.clone(),
        Arc::new(Owners {
            facts: Default::default(),
            unreadable: false,
            ttls: SweepTtls {
                node_run: std::time::Duration::ZERO,
            },
            asked: Default::default(),
        }),
        Arc::new(ReaperGauge::default()),
    )
    .with_hosted(w.hosted.registry().clone());
    let tally = sweep
        .run_with(SweepTtls {
            node_run: std::time::Duration::ZERO,
        })
        .await
        .unwrap();
    assert_eq!(tally.killed, 2);
    assert!(
        w.tmux.has(live.id()),
        "a recorded live session is never swept"
    );
    assert!(!w.tmux.has(ended.id()));
    assert!(!w.tmux.has("pdo-hosted-stray"));
}

#[tokio::test]
async fn the_zoom_of_a_session_is_an_operation_recorded_and_published() {
    let w = World::new();
    let session = w
        .hosted
        .open(EXT, &alice(), OpenSession::agent("s"))
        .await
        .unwrap();
    assert_eq!(session.terminal_zoom, 100, "a new session is at 100 %");

    let zoomed = w.hosted.zoom(EXT, &alice(), "s", 150).await.unwrap();
    assert_eq!(zoomed.terminal_zoom, 150);
    let asked = w.host.asked().last().cloned().unwrap();
    assert_eq!(asked.resource, ResourceKind::Session);
    assert_eq!(asked.verb, Verb::Action("zoom".into()));
    assert_eq!(asked.target.as_deref(), Some(session.id.as_str()));
    let published = w
        .host
        .events()
        .iter()
        .filter_map(|(_, event)| HostedSessionChanged::from_event(event))
        .next_back()
        .unwrap();
    assert_eq!(published.session.terminal_zoom, 150, "every Poste follows");
    assert_eq!(w.session("s").terminal_zoom, 150, "recorded");
    assert_eq!(w.hosted.zoom_of(&alice(), &session.id), Ok(Some(150)));
    assert_eq!(
        w.hosted.zoom_of(&alice(), "pdo-run1-impl-iter-1"),
        Ok(None),
        "any other session carries none"
    );

    // From any Poste, by its name; an ended session keeps its zoom.
    w.hosted.terminate(EXT, &alice(), "s").await.unwrap();
    let by_id = w.hosted.zoom_by_id(&bob(), &session.id, 75).await.unwrap();
    assert_eq!(by_id.terminal_zoom, 75);
    assert_eq!(by_id.state, HostedState::Ended);
}

#[tokio::test]
async fn a_zoom_out_of_range_or_refused_changes_nothing() {
    let w = World::new();
    let session = w
        .hosted
        .open(EXT, &alice(), OpenSession::agent("s"))
        .await
        .unwrap();
    for zoom in [0, 49, 201] {
        let refused = w.hosted.zoom(EXT, &alice(), "s", zoom).await.unwrap_err();
        assert_eq!(refused.status, 400, "{zoom}");
    }
    assert!(matches!(
        w.hosted.zoom_by_id(&alice(), &session.id, 300).await,
        Err(HostedZoomError::OutOfRange(_))
    ));
    assert_eq!(
        w.hosted
            .registry()
            .find(EXT, "s")
            .unwrap()
            .session
            .terminal_zoom,
        100
    );
    assert_eq!(
        w.hosted
            .zoom(EXT, &alice(), "nope", 100)
            .await
            .unwrap_err()
            .status,
        404
    );
    assert!(matches!(
        w.hosted.zoom_by_id(&alice(), "pdo-hosted-none", 100).await,
        Err(HostedZoomError::NotFound(_))
    ));

    let w = World::with(Host::refusing());
    let refused = w.hosted.zoom_by_id(&alice(), "pdo-hosted-none", 999).await;
    assert!(
        matches!(refused, Err(HostedZoomError::Refused(_))),
        "a refused caller learns nothing of the session, nor of its zoom"
    );
    let w = World::with(Host::refusing_verbs(&[Verb::Read]));
    let id = w.opened(OpenSession::agent("s")).await.id;
    assert!(
        w.hosted.zoom_of(&alice(), &id).is_err(),
        "who may not read the session does not read its zoom"
    );
}

#[tokio::test]
async fn the_detail_reads_and_drives_a_session_by_its_id_with_the_extensions_gestures() {
    use pdo_session::domain::hosted::HostedSessionEventKind::*;
    let w = World::new();
    let session = w
        .hosted
        .open(EXT, &alice(), OpenSession::agent("a"))
        .await
        .unwrap();
    let id = session.id.as_str();

    let read = w.hosted.read_by_id(&bob(), id).unwrap();
    assert_eq!(read.session.key, "a");
    assert_eq!(w.host.asked().last().unwrap().verb, Verb::Read);

    let configured = w
        .hosted
        .configure_by_id(&bob(), id, HostedConfig::default().with_model("opus"))
        .await
        .unwrap();
    assert_eq!(configured.config.model.as_deref(), Some("opus"));
    assert_eq!(
        w.host.asked().last().unwrap().verb,
        Verb::Action("configure".into())
    );

    let ended = w.hosted.terminate_by_id(&bob(), id).await.unwrap();
    assert_eq!(ended.state, HostedState::Ended);
    assert_eq!(ended.end_reason, Some(EndReason::Terminated));
    assert_eq!(
        w.host.asked().last().unwrap().verb,
        Verb::Action("terminate".into())
    );
    let relaunched = w.hosted.relaunch_by_id(&bob(), id).await.unwrap();
    assert_eq!(relaunched.state, HostedState::Running);
    assert_eq!(
        relaunched.started_by,
        Some(bob()),
        "who relaunched it starts it"
    );

    let events = w.hosted.events_by_id(&alice(), id).unwrap();
    let kinds: Vec<_> = events.iter().map(|e| e.kind).collect();
    assert_eq!(
        kinds,
        [Opened, Running, Configured, Terminated, Relaunched, Running]
    );
    assert_eq!(events[0].by, Some(alice()));
    assert_eq!(events[3].by, Some(bob()), "terminated by bob");

    let live = w.runs.live_dir(session.run_id.as_deref().unwrap());
    std::fs::write(live.join("progress.md"), "# 50 %").unwrap();
    let listed = w.hosted.live_by_id(&alice(), id).unwrap();
    assert_eq!(listed[0].path, "progress.md");
    assert_eq!(
        w.hosted
            .live_artifact_by_id(&alice(), id, "progress.md")
            .unwrap(),
        b"# 50 %"
    );
    assert_eq!(
        w.hosted
            .live_artifact_by_id(&alice(), id, "../session.json")
            .unwrap_err()
            .status(),
        400
    );

    let refused = w.hosted.relaunch_by_id(&alice(), id).await.unwrap_err();
    assert_eq!(refused.status(), 409, "a live session does not relaunch");
    for unknown in [
        w.hosted
            .read_by_id(&alice(), "pdo-hosted-none")
            .unwrap_err(),
        w.hosted
            .live_by_id(&alice(), "pdo-hosted-none")
            .unwrap_err(),
        w.hosted
            .terminate_by_id(&alice(), "pdo-hosted-none")
            .await
            .unwrap_err(),
    ] {
        assert_eq!(unknown.status(), 404);
    }

    let w = World::with(Host::refusing());
    let none = "pdo-hosted-none";
    for refused in [
        w.hosted.read_by_id(&alice(), none).unwrap_err(),
        w.hosted.events_by_id(&alice(), none).unwrap_err(),
        w.hosted.live_by_id(&alice(), none).unwrap_err(),
        w.hosted.terminate_by_id(&alice(), none).await.unwrap_err(),
    ] {
        assert!(
            matches!(refused, HostedByIdError::Refused(_)),
            "a refused caller learns nothing: {refused:?}"
        );
    }
}
