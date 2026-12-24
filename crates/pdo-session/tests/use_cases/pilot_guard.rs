//! The Garde de pilotage of a Session hébergée: an Operation of its extension
//! the core asks, in addition to its own, before every gesture that drives its
//! terminal. A person it refuses gets nothing of the terminal, not even a
//! read-only view; a session without one is driven as before.

use std::sync::Arc;

use pdo_extension_api::{HostedConfig, OpenSession};
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use pdo_session::application::attach::{AttachError, AttachTerminal};
use pdo_session::application::declared_wait::{LiftWait, TypedInput};
use pdo_session::application::hosted::{Hosted, HostedByIdError, HostedPorts};
use pdo_session::application::ports::{BoxFuture, RunProjects};
use pdo_session::application::session_ledger::SessionLedger;
use pdo_session::application::terminal::{Admission, Terminals};
use tokio::sync::mpsc;

use crate::fakes::{Cap, FakeTmux, Harnesses, Host, HostedRecords, Places, Waits, Window};

const HOSTED: &str = "pdo-hosted-1a2b3c4d5e6f";
const EXT: &str = "fake";

fn pilot() -> Verb {
    Verb::Action("pilot".into())
}

/// The guard an extension names: `test/note` × `pilot` on `n1`, in `p1`.
fn guard() -> Operation {
    Operation::new(
        ResourceKind::Extension {
            extension: "test".into(),
            kind: "note".into(),
        },
        pilot(),
    )
    .on("n1")
    .in_projects(["p1"])
}

/// Every Session hébergée is in `p1`, under `guard`; no Run is in any Projet.
struct Guarded(Option<Operation>);

impl RunProjects for Guarded {
    fn projects_of_run<'a>(&'a self, _run_id: &'a str) -> BoxFuture<'a, Vec<String>> {
        Box::pin(async { Vec::new() })
    }

    fn projects_of_hosted(&self, _session: &str) -> Vec<String> {
        vec!["p1".into()]
    }

    fn pilot_guard_of_hosted(&self, _session: &str) -> Option<Operation> {
        self.0.clone()
    }
}

fn terminals(host: Arc<Host>, guard: Option<Operation>) -> Terminals {
    Terminals::new(
        Arc::new(FakeTmux::default()),
        LiftWait::new(
            Arc::new(Waits::default()),
            Arc::new(TypedInput::default()),
            host.clone(),
        ),
        host,
    )
    .with_projects(Arc::new(Guarded(guard)))
}

fn verbs(host: &Host) -> Vec<Verb> {
    host.asked().into_iter().map(|op| op.verb).collect()
}

#[tokio::test]
async fn a_refused_guard_gets_no_terminal_not_even_read_only() {
    let host = Host::refusing_verbs(&[pilot()]);
    let refused = terminals(host.clone(), Some(guard()))
        .admit(&Actor::LocalOperator, HOSTED)
        .await
        .unwrap_err();
    assert_eq!(refused.sentence(), "You may not do this.");
    assert_eq!(verbs(&host), [pilot()], "nor attach nor read is asked");
    assert_eq!(
        host.asked()[0],
        guard(),
        "the guard, as the extension wrote it"
    );
}

#[tokio::test]
async fn a_granted_guard_is_asked_before_the_attach_and_drives() {
    let host = Host::allowing();
    assert_eq!(
        terminals(host.clone(), Some(guard()))
            .admit(&Actor::LocalOperator, HOSTED)
            .await,
        Ok(Admission::Drives)
    );
    assert_eq!(verbs(&host), [pilot(), Verb::Action("attach".into())]);
}

#[tokio::test]
async fn a_granted_guard_without_the_attach_watches_read_only_as_before() {
    let host = Host::refusing_verbs(&[Verb::Action("attach".into())]);
    let admission = terminals(host.clone(), Some(guard()))
        .admit(&Actor::LocalOperator, HOSTED)
        .await;
    assert!(
        matches!(admission, Ok(Admission::ReadOnly(_))),
        "{admission:?}"
    );
    assert_eq!(
        verbs(&host),
        [pilot(), Verb::Action("attach".into()), Verb::Read]
    );
}

#[tokio::test]
async fn a_session_without_a_guard_or_of_a_run_is_admitted_as_before() {
    for session in [HOSTED, "pdo-mgr-20260912-100000-a11ce01"] {
        let host = Host::refusing_verbs(&[pilot()]);
        let guard = (session != HOSTED).then(guard);
        assert_eq!(
            terminals(host.clone(), guard)
                .admit(&Actor::LocalOperator, session)
                .await,
            Ok(Admission::Drives),
            "{session}"
        );
        assert_eq!(verbs(&host), [Verb::Action("attach".into())], "{session}");
    }
}

#[tokio::test]
async fn a_refused_guard_takes_no_control() {
    let host = Host::refusing_verbs(&[pilot()]);
    let t = terminals(host.clone(), Some(guard()));
    let (pilot_tx, _pilot_rx) = mpsc::unbounded_channel();
    let (spectator_tx, _spectator_rx) = mpsc::unbounded_channel();
    let _pilot = t
        .registry()
        .join(HOSTED, Some("A".into()), Actor::LocalOperator, pilot_tx);
    let spectator = t
        .registry()
        .join(HOSTED, Some("B".into()), Actor::LocalOperator, spectator_tx);
    assert!(
        !t.take_control(&Actor::LocalOperator, HOSTED, spectator.id)
            .await
    );
    assert!(spectator
        .spectator
        .load(std::sync::atomic::Ordering::SeqCst));
    assert_eq!(verbs(&host), [pilot()], "take_control is not asked");
}

#[tokio::test]
async fn a_refused_guard_pops_out_no_window() {
    let window = Arc::new(Window::default());
    let host = Host::refusing_verbs(&[pilot()]);
    let attach = AttachTerminal::new(Arc::new(FakeTmux::default()), window.clone(), host.clone())
        .with_projects(Arc::new(Guarded(Some(guard()))));
    assert!(matches!(
        attach.session(&Actor::LocalOperator, HOSTED).await,
        Err(AttachError::Refused(_))
    ));
    assert!(window.opened.lock().unwrap().is_empty());
    assert_eq!(verbs(&host), [pilot()]);
}

#[tokio::test]
async fn a_concealed_guard_refusal_pops_out_no_window_as_for_no_session() {
    let window = Arc::new(Window::default());
    let host = Host::concealing_verbs(&[pilot()]);
    let attach = AttachTerminal::new(Arc::new(FakeTmux::default()), window.clone(), host)
        .with_projects(Arc::new(Guarded(Some(guard()))));
    assert_eq!(
        attach.session(&Actor::LocalOperator, HOSTED).await,
        Err(AttachError::NotFound {
            session: HOSTED.into()
        })
    );
    assert!(window.opened.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_terminal_exists_on_this_tmux_or_for_a_run() {
    let tmux = Arc::new(FakeTmux::default());
    tmux.sessions
        .lock()
        .unwrap()
        .insert(HOSTED.into(), String::new());
    let host = Host::allowing();
    let t = Terminals::new(
        tmux,
        LiftWait::new(
            Arc::new(Waits::default()),
            Arc::new(TypedInput::default()),
            host.clone(),
        ),
        host,
    );
    assert!(t.exists(HOSTED));
    assert!(t.exists("pdo-mgr-r1"), "a Run's may run on another machine");
    assert!(!t.exists("pdo-hosted-000000000000"));
    assert!(!t.exists("nope"));
}

fn hosted(host: Arc<Host>, tmux: Arc<FakeTmux>) -> (Arc<Hosted>, tempfile::TempDir) {
    let home = tempfile::tempdir().unwrap();
    let hosted = Hosted::new(
        HostedPorts {
            store: Arc::new(HostedRecords::default()),
            places: Arc::new(Places {
                home: Some(home.path().to_path_buf()),
                repo: None,
            }),
            harness: Arc::new(Harnesses::default()),
            admission: Arc::new(Cap::default()),
        },
        tmux.clone(),
        host.clone(),
        Arc::new(SessionLedger::new(tmux, host)),
        6172,
        None,
    );
    (Arc::new(hosted), home)
}

#[tokio::test]
async fn the_registry_gives_the_guard_a_session_was_opened_with() {
    let (hosted, _home) = hosted(Host::allowing(), Arc::new(FakeTmux::default()));
    let guarded = hosted
        .open(
            EXT,
            &Actor::LocalOperator,
            OpenSession::shell("g").guarded_by(guard()),
        )
        .await
        .unwrap();
    let free = hosted
        .open(EXT, &Actor::LocalOperator, OpenSession::shell("f"))
        .await
        .unwrap();
    assert_eq!(guarded.pilot_guard, Some(guard()));
    assert_eq!(hosted.registry().pilot_guard_of(&guarded.id), Some(guard()));
    assert_eq!(hosted.registry().pilot_guard_of(&free.id), None);
    assert_eq!(
        hosted.registry().pilot_guard_of("pdo-hosted-unknown00"),
        None
    );
}

#[tokio::test]
async fn a_refused_guard_types_configures_relaunches_and_terminates_nothing() {
    let host = Host::refusing_verbs(&[pilot()]);
    let tmux = Arc::new(FakeTmux::default());
    let (hosted, _home) = hosted(host.clone(), tmux.clone());
    let open = OpenSession::agent("g").in_project("p1").guarded_by(guard());
    let session = hosted.open(EXT, &Actor::LocalOperator, open).await.unwrap();
    let me = Actor::LocalOperator;

    let typed = hosted.type_text(EXT, &me, "g", "x").await.unwrap_err();
    assert_eq!(typed.status, 403);
    assert_eq!(typed.denied.unwrap().sentence(), "You may not do this.");
    assert!(tmux.pasted_without_enter.lock().unwrap().is_empty());

    let config = HostedConfig::default().with_prompt("other");
    assert_eq!(
        hosted
            .configure(EXT, &me, "g", config.clone())
            .await
            .unwrap_err()
            .status,
        403
    );
    assert!(matches!(
        hosted.configure_by_id(&me, &session.id, config).await,
        Err(HostedByIdError::Refused(_))
    ));
    assert_eq!(
        hosted.registry().by_id(&session.id).unwrap().session.config,
        HostedConfig::default()
    );

    // Terminating stops what its starter runs: the guard is asked.
    assert_eq!(
        hosted.terminate(EXT, &me, "g").await.unwrap_err().status,
        403
    );
    assert!(matches!(
        hosted.terminate_by_id(&me, &session.id),
        Err(HostedByIdError::Refused(_))
    ));
    assert!(hosted.registry().by_id(&session.id).unwrap().is_live());

    // Zooming and reading drive nothing: the guard is not asked.
    let before = host.asked().len();
    hosted.zoom(EXT, &me, "g", 150).await.unwrap();
    hosted.read_by_id(&me, &session.id).unwrap();
    assert!(!host.asked()[before..].iter().any(|op| op.verb == pilot()));

    let launches = tmux.created.lock().unwrap().len();
    assert_eq!(
        hosted.relaunch(EXT, &me, "g").await.unwrap_err().status,
        403
    );
    assert!(matches!(
        hosted.relaunch_by_id(&me, &session.id).await,
        Err(HostedByIdError::Refused(_))
    ));
    assert_eq!(tmux.created.lock().unwrap().len(), launches);
}

#[tokio::test]
async fn a_concealed_guard_refusal_changes_nothing_as_for_no_session() {
    let host = Host::concealing_verbs(&[pilot()]);
    let (hosted, _home) = hosted(host, Arc::new(FakeTmux::default()));
    let open = OpenSession::agent("g").in_project("p1").guarded_by(guard());
    let session = hosted.open(EXT, &Actor::LocalOperator, open).await.unwrap();
    let me = Actor::LocalOperator;
    let config = HostedConfig::default().with_prompt("other");
    let configured = hosted.configure_by_id(&me, &session.id, config).await;
    assert!(
        matches!(&configured, Err(HostedByIdError::Refusal(r)) if r.status == 404 && r.denied.is_none()),
        "{configured:?}"
    );
    let terminated = hosted.terminate_by_id(&me, &session.id);
    assert!(
        matches!(&terminated, Err(HostedByIdError::Refusal(r)) if r.status == 404 && r.denied.is_none()),
        "{terminated:?}"
    );
    assert!(hosted.registry().by_id(&session.id).unwrap().is_live());
    let relaunched = hosted.relaunch_by_id(&me, &session.id).await;
    assert!(
        matches!(&relaunched, Err(HostedByIdError::Refusal(r)) if r.status == 404 && r.denied.is_none()),
        "{relaunched:?}"
    );
}

#[tokio::test]
async fn a_granted_guard_types_with_the_guard_asked_first() {
    let host = Host::allowing();
    let tmux = Arc::new(FakeTmux::default());
    let (hosted, _home) = hosted(host.clone(), tmux.clone());
    let open = OpenSession::agent("g").in_project("p1").guarded_by(guard());
    hosted.open(EXT, &Actor::LocalOperator, open).await.unwrap();
    let before = host.asked().len();
    hosted
        .type_text(EXT, &Actor::LocalOperator, "g", "x")
        .await
        .unwrap();
    assert_eq!(
        host.asked()[before..]
            .iter()
            .map(|op| op.verb.clone())
            .collect::<Vec<_>>(),
        [pilot(), Verb::Action("type".into())]
    );
    assert_eq!(tmux.pasted_without_enter.lock().unwrap().len(), 1);
}
