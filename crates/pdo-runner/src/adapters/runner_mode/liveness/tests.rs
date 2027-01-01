//! A session launched again while a beat runs (CORE-727): the beat found the
//! one before it dead, and neither says so of the new one nor stops probing
//! it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use pdo_session::application::ports::Tmux;

use super::super::handle::handle;
use super::super::tests::side_over;
use super::super::RunnerSide;
use crate::adapters::embedded::testing::{FakeTmux, LossySink};
use crate::domain::contract::{
    AttemptKey, Iterations, NodeCommand, NodeTail, Reply, ResumeCommand, RunnerEvent,
    RunnerRequest, SessionOp, SessionProbe,
};
use crate::domain::guarantees::ProbeCache;

const MANAGER: &str = "pdo-mgr-r";
const NODE: &str = "pdo-r-n-iter-1";

struct Rig {
    side: Arc<RunnerSide>,
    tmux: Arc<FakeTmux>,
    sent: Arc<LossySink>,
    dir: tempfile::TempDir,
}

impl Rig {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (tmux, sent) = (
            Arc::new(FakeTmux::default()),
            Arc::new(LossySink::default()),
        );
        let side = side_over(dir.path(), tmux.clone(), sent.clone());
        Self {
            side,
            tmux,
            sent,
            dir,
        }
    }

    fn command(&self, session: &str, attempt: u32) -> NodeCommand {
        NodeCommand {
            key: AttemptKey::new("r", "n", 1, attempt),
            session: session.into(),
            repo: self.dir.path().to_path_buf(),
            branch: None,
            secondary_repos: vec![],
            profile: None,
            skills: vec![],
            working_dir: self.dir.path().to_path_buf(),
            prompt: "echo hi".into(),
            tail: NodeTail::Script {
                timeout_secs: 5,
                env: vec![],
            },
            sandbox: None,
            turn_end_hook: false,
            interactive: false,
            session_env: vec![],
            iterations: Iterations::InSequence,
            hosted: None,
            unopened: None,
        }
    }

    /// The Reprise of a node on the Runner it left: the same Tentative. Its
    /// harness is claude with a binary of the rig: the resume looks for it, and
    /// the machine of the test may have no harness installed.
    fn resume(&self, session: &str, attempt: u32) -> RunnerRequest {
        let binary = self.dir.path().join("installed-harness");
        std::fs::write(&binary, "").unwrap();
        let mut harness = pdo_harness::registry::claude();
        harness.binary = binary.to_string_lossy().into_owned();
        RunnerRequest::ResumeNode(ResumeCommand {
            key: AttemptKey::new("r", "n", 1, attempt),
            session: session.into(),
            working_dir: self.dir.path().to_path_buf(),
            harness: Box::new(harness),
            effort: None,
            session_id: Some("conversation".into()),
            sandbox: None,
            turn_end_hook: false,
            interactive: false,
            session_env: vec![],
            message: None,
            model: None,
            hosted: None,
        })
    }

    fn ask(&self, request: RunnerRequest) {
        asked(&self.side, request);
    }

    fn stop(&self, session: &str) {
        self.ask(RunnerRequest::Session {
            session: session.into(),
            op: SessionOp::Kill,
        });
    }

    /// Ask `request` once the next beat has found its session dead.
    fn ask_during_the_next_beat(&self, request: RunnerRequest) {
        let side = self.side.clone();
        *self.tmux.once_absent.lock().unwrap() = Some(Box::new(move || asked(&side, request)));
    }

    /// One beat: what its report says of the sessions.
    fn beat(&self) -> Vec<SessionProbe> {
        self.sent.delivered.lock().unwrap().clear();
        self.side.beat();
        let sent = self.sent.delivered.lock().unwrap();
        sent.iter()
            .find_map(|event| match &event.event {
                RunnerEvent::SessionsProbe { sessions, .. } => Some(sessions.clone()),
                _ => None,
            })
            .expect("a beat reports the sessions")
    }

    fn told_an_end(&self) -> bool {
        let sent = self.sent.delivered.lock().unwrap();
        sent.iter()
            .any(|event| matches!(event.event, RunnerEvent::SessionEnded { .. }))
    }
}

fn asked(side: &Arc<RunnerSide>, request: RunnerRequest) {
    let reply = handle(side, request, None);
    assert!(matches!(reply, Reply::Ok { .. }), "{reply:?}");
}

fn said(probes: &[SessionProbe]) -> Vec<(&str, bool)> {
    probes
        .iter()
        .map(|p| (p.session.as_str(), p.alive))
        .collect()
}

#[test]
fn an_infra_session_launched_again_during_a_beat_stays_probed_and_is_not_told_dead() {
    let rig = Rig::new();
    let start = || RunnerRequest::LaunchInfra(rig.command(MANAGER, 1));
    rig.ask(start());
    assert_eq!(said(&rig.beat()), [(MANAGER, true)]);

    rig.stop(MANAGER);
    rig.ask_during_the_next_beat(start());
    let during = rig.beat();
    assert!(rig.tmux.session_exists(MANAGER), "launched again");
    assert_eq!(said(&during), [], "its death is the one before it's");

    // What the daemon makes of that report, read after its launch.
    let mut daemon = ProbeCache::new(Duration::from_secs(30));
    daemon.launched(MANAGER);
    daemon.report(during, None, Instant::now());
    assert_eq!(daemon.alive(MANAGER, Instant::now()), Some(true));

    assert_eq!(said(&rig.beat()), [(MANAGER, true)], "still probed");
}

#[test]
fn a_node_session_launched_again_during_a_beat_stays_probed_and_is_not_told_dead() {
    let rig = Rig::new();
    rig.ask(RunnerRequest::LaunchNode(rig.command(NODE, 1)));
    rig.stop(NODE);
    rig.ask_during_the_next_beat(RunnerRequest::LaunchNode(rig.command(NODE, 2)));
    assert_eq!(said(&rig.beat()), []);
    assert!(!rig.told_an_end());
    assert_eq!(said(&rig.beat()), [(NODE, true)], "still probed");
}

/// Set aside then resumed at once on the Runner it left: the beat that found
/// the stopped session dead sees the same Tentative, run by another session.
#[test]
fn a_node_resumed_during_a_beat_under_its_tentative_is_not_told_dead() {
    let rig = Rig::new();
    rig.ask(RunnerRequest::LaunchNode(rig.command(NODE, 1)));
    // Stopped once the beat knows what it ran, before it looks for it.
    rig.tmux.kill(NODE);
    let (side, resume) = (rig.side.clone(), rig.resume(NODE, 1));
    *rig.tmux.once_absent.lock().unwrap() = Some(Box::new(move || {
        let op = SessionOp::Kill;
        let session = NODE.into();
        asked(&side, RunnerRequest::Session { session, op });
        asked(&side, resume);
    }));
    assert_eq!(said(&rig.beat()), []);
    assert!(!rig.told_an_end(), "the death is the stopped session's");
    assert_eq!(said(&rig.beat()), [(NODE, true)], "still probed");

    // Its own death is told.
    rig.tmux.kill(NODE);
    assert_eq!(said(&rig.beat()), [(NODE, false)]);
    assert!(rig.told_an_end());
}

#[test]
fn a_session_found_dead_is_told_once_then_no_longer_probed() {
    let rig = Rig::new();
    rig.ask(RunnerRequest::LaunchInfra(rig.command(MANAGER, 1)));
    rig.stop(MANAGER);
    assert_eq!(said(&rig.beat()), [(MANAGER, false)]);
    assert_eq!(said(&rig.beat()), []);
    // Launched again after that beat, it is probed as any other.
    rig.ask(RunnerRequest::LaunchInfra(rig.command(MANAGER, 1)));
    assert_eq!(said(&rig.beat()), [(MANAGER, true)]);
}

#[test]
fn a_session_stopped_again_after_its_relaunch_is_told_dead_by_the_next_beat() {
    let rig = Rig::new();
    let start = || RunnerRequest::LaunchInfra(rig.command(MANAGER, 1));
    rig.ask(start());
    rig.stop(MANAGER);
    rig.ask_during_the_next_beat(start());
    rig.beat();
    rig.stop(MANAGER);
    assert_eq!(said(&rig.beat()), [(MANAGER, false)]);
}

/// CORE-763: a resume without the harness's binary answers so, as a launch
/// does, and touches no session.
#[test]
fn a_resume_whose_harness_is_not_on_the_runner_is_refused_naming_it() {
    let rig = Rig::new();
    let mut harness = pdo_harness::registry::claude();
    harness.binary = "pdo-no-such-binary".into();
    let resume = ResumeCommand {
        key: AttemptKey::new("r", "n", 1, 1),
        session: NODE.into(),
        working_dir: rig.dir.path().to_path_buf(),
        harness: Box::new(harness),
        effort: None,
        session_id: Some("s".into()),
        sandbox: None,
        turn_end_hook: false,
        interactive: false,
        session_env: vec![],
        message: None,
        model: None,
        hosted: None,
    };
    let Reply::Err { message } = handle(&rig.side, RunnerRequest::ResumeNode(resume), None) else {
        panic!("resumed without its harness");
    };
    assert!(
        message.starts_with("harness_missing: harness `claude` not found on Runner"),
        "{message}"
    );
    assert!(!rig.tmux.session_exists(NODE));
}
