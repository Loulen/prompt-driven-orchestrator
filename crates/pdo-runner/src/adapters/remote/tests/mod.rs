//! The daemon's end of a provided Runner, and the registry routing to it,
//! against a fake Runner end that answers the wire in process.

mod fake;
mod reconciled;

use fake::*;

use std::path::PathBuf;
use std::time::Duration;

use pdo_extension_api::{AssignmentRequest, RunnerId};

use crate::application::sessions::Sessions;
use crate::application::Runner;
use crate::domain::contract::{
    AgentCall, AttemptKey, FromRunner, RunnerEvent, RunnerRequest, Sequenced, SessionProbe,
    ToRunner,
};

#[tokio::test(flavor = "multi_thread")]
async fn a_launch_on_a_provided_runner_names_the_runners_paths() {
    let w = world();
    assigned(&w, "20261130-000001-abc0001");
    let wt = w
        .repo
        .path()
        .join(".pdo/runs/20261130-000001-abc0001/worktree");
    let prompt = format!("read {}/.pdo/artifacts/x.md", wt.display());
    let registry = w.registry.clone();
    let cmd = command("20261130-000001-abc0001", wt, prompt);
    let launched = tokio::task::spawn_blocking(move || registry.launch_node(&cmd))
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(launched.event, RunnerEvent::NodeLaunched { .. }));
    let requests = w.end.requests.lock().unwrap().clone();
    assert!(
        matches!(requests[0], RunnerRequest::Hello(_)),
        "{requests:?}"
    );
    let sent = requests
        .iter()
        .find_map(|r| match r {
            RunnerRequest::LaunchNode(c) => Some(c.clone()),
            _ => None,
        })
        .expect("a launch reached the Runner");
    assert_eq!(
        sent.working_dir,
        PathBuf::from("/runner/20261130-000001-abc0001/.pdo/runs/20261130-000001-abc0001/worktree")
    );
    assert_eq!(
        sent.prompt,
        "read /runner/20261130-000001-abc0001/.pdo/runs/20261130-000001-abc0001/worktree/.pdo/artifacts/x.md"
    );
    // The session is alive for the decision side, until reported otherwise.
    assert!(w
        .registry
        .session_alive("pdo-20261130-000001-abc0001-n-iter-1"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_on_no_provided_runner_never_reaches_the_link() {
    let w = world();
    *w.end.assign_to.lock().unwrap() = None;
    let affectation = w.registry.assign(
        &AssignmentRequest::new("20261130-000002-abc0002"),
        w.repo.path(),
    );
    assert_eq!(affectation.runner(), None);
    assert!(w.registry.provided_for("20261130-000002-abc0002").is_none());
    assert!(!w
        .registry
        .session_alive("pdo-20261130-000002-abc0002-n-iter-1"));
    assert!(w.end.requests.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sandboxed_run_a_panicking_provider_and_a_repository_without_remote_stay_embedded() {
    let w = world();
    let sandboxed = AssignmentRequest::new("s").sandboxed(true);
    assert_eq!(w.registry.assign(&sandboxed, w.repo.path()).runner(), None);
    let bare = tempfile::tempdir().unwrap();
    git(bare.path(), &["init", "-q"]);
    assert_eq!(
        w.registry
            .assign(&AssignmentRequest::new("n"), bare.path())
            .runner(),
        None
    );
    *w.end.panics.lock().unwrap() = true;
    assert_eq!(
        w.registry
            .assign(&AssignmentRequest::new("p"), w.repo.path())
            .runner(),
        None
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_waits_or_is_refused_is_on_no_runner_unless_sandboxed() {
    use crate::application::registry::Placed;
    use pdo_extension_api::{Assignment, AssignmentRefusal};
    let w = world();
    *w.end.answer.lock().unwrap() = Some(Assignment::Wait);
    assert_eq!(
        w.registry
            .assign(&AssignmentRequest::new("w"), w.repo.path()),
        Placed::Waits
    );
    assert!(w.registry.provided_for("w").is_none());
    let refusal = AssignmentRefusal::new("none", "nobody carries it").with_remedy("add one");
    *w.end.answer.lock().unwrap() = Some(Assignment::Refused(refusal.clone()));
    assert_eq!(
        w.registry
            .assign(&AssignmentRequest::new("r"), w.repo.path()),
        Placed::Refused(refusal)
    );
    // A sandboxed Run stays on the embedded Runner, whatever the answer.
    assert_eq!(
        w.registry
            .assign(&AssignmentRequest::new("s").sandboxed(true), w.repo.path()),
        Placed::embedded()
    );
    assert!(w.end.requests.lock().unwrap().is_empty());
    assert!(w.end.forgotten.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_runner_without_heartbeat_has_sessions_unknown_never_dead() {
    let w = world();
    assigned(&w, "20261130-000003-abc0003");
    let registry = w.registry.clone();
    let session = "pdo-20261130-000003-abc0003-n-iter-1";
    // A report: the session is dead.
    let end = w.end.clone();
    tokio::task::spawn_blocking(move || {
        let _ = registry.inventory(&[(
            AttemptKey::new("20261130-000003-abc0003", "n", 1, 1),
            session.into(),
        )]);
        end.send_from_runner(FromRunner::Event(Sequenced {
            seq: 9,
            event: RunnerEvent::SessionsProbe {
                sessions: vec![SessionProbe {
                    session: session.into(),
                    alive: false,
                    last_output_ms: None,
                    closed_ms: Some(1),
                }],
            },
        }));
    })
    .await
    .unwrap();
    assert!(!w.registry.session_alive(session), "reported dead");
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(w.registry.session_alive(session), "heartbeat late: unknown");
    assert_eq!(
        w.registry
            .provided_for("20261130-000003-abc0003")
            .unwrap()
            .server_alive(),
        None
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unreachable_runner_keeps_every_candidate_of_its_inventory() {
    let w = world();
    assigned(&w, "20261130-000004-abc0004");
    *w.end.reachable.lock().unwrap() = false;
    let registry = w.registry.clone();
    let live = tokio::task::spawn_blocking(move || {
        registry.inventory(&[(
            AttemptKey::new("20261130-000004-abc0004", "n", 1, 1),
            "s".into(),
        )])
    })
    .await
    .unwrap();
    assert!(live[0].session_alive);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_reliable_event_of_the_runner_reaches_the_decision_side_its_heartbeat_does_not() {
    let mut w = world();
    assigned(&w, "20261130-000005-abc0005");
    let registry = w.registry.clone();
    tokio::task::spawn_blocking(move || {
        let _ = registry.inventory(&[(
            AttemptKey::new("20261130-000005-abc0005", "n", 1, 1),
            "s".into(),
        )]);
    })
    .await
    .unwrap();
    let end = w.end.clone();
    let key = AttemptKey::new("20261130-000005-abc0005", "n", 1, 1);
    let completion = RunnerEvent::CompletionRequested {
        key: key.clone(),
        call: None,
        files: vec![],
    };
    end.send_from_runner(FromRunner::Event(Sequenced {
        seq: 1,
        event: RunnerEvent::Heartbeat,
    }));
    end.send_from_runner(FromRunner::Event(Sequenced {
        seq: 2,
        event: completion.clone(),
    }));
    let got = w.events.recv().await.unwrap();
    assert_eq!(got.event, completion);
    assert!(w.events.try_recv().is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lost_runner_refuses_commands_and_a_new_affectation_reaches_it_afresh() {
    let w = world();
    assigned(&w, "20261130-000006-abc0006");
    assert_eq!(
        w.registry.runs_on(&RunnerId::new("r1")),
        vec!["20261130-000006-abc0006"]
    );
    w.registry.mark_lost(&RunnerId::new("r1"), "gone");
    assert!(w.registry.is_lost(&RunnerId::new("r1")));
    let registry = w.registry.clone();
    let wt = w
        .repo
        .path()
        .join(".pdo/runs/20261130-000006-abc0006/worktree");
    let refused = tokio::task::spawn_blocking(move || {
        registry.launch_node(&command("20261130-000006-abc0006", wt, String::new()))
    })
    .await
    .unwrap();
    assert!(refused.unwrap_err().to_string().contains("declared lost"));
    let fresh = w.registry.fresh(&RunnerId::new("r1")).unwrap();
    assert!(!fresh.is_lost());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_call_relayed_by_the_runner_is_answered_by_the_daemons_api() {
    let w = world();
    assigned(&w, "20261130-000007-abc0007");
    let registry = w.registry.clone();
    tokio::task::spawn_blocking(move || {
        let _ = registry.inventory(&[(
            AttemptKey::new("20261130-000007-abc0007", "n", 1, 1),
            "s".into(),
        )]);
    })
    .await
    .unwrap();
    // The fake end records what the daemon sends besides requests.
    w.end.send_from_runner(FromRunner::AgentCall(AgentCall {
        id: 4,
        method: "GET".into(),
        path: "/health".into(),
        headers: vec![],
        body: vec![],
    }));
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let answered = w.end.others.lock().unwrap().iter().any(|m| {
            matches!(m, ToRunner::AgentReply(r) if r.id == 4 && r.status == 200 && r.body == b"/health")
        });
        if answered {
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "no answer relayed");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// A lost Runner is logged once, where it is declared lost: a probe of one of
/// its sessions (a pane read every two seconds) answers « nothing » quietly
/// instead of a WARN per probe, which flooded the log until the daemon stopped
/// (CORE-405 FP).
#[tokio::test(flavor = "multi_thread")]
async fn a_probe_of_a_session_on_a_lost_runner_logs_nothing() {
    #[derive(Clone, Default)]
    struct Logged(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
    impl std::io::Write for Logged {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    let w = world();
    assigned(&w, "20261130-000011-abc0011");
    let runner = w.registry.provided_for("20261130-000011-abc0011").unwrap();
    w.registry.mark_lost(&RunnerId::new("r1"), "gone");
    let logged = Logged::default();
    let writer = logged.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || writer.clone())
        .with_max_level(tracing::Level::WARN)
        .finish();
    let capture = tokio::task::spawn_blocking(move || {
        tracing::subscriber::with_default(subscriber, || {
            runner
                .tmux()
                .capture("pdo-20261130-000011-abc0011-n-iter-1")
        })
    })
    .await
    .unwrap();
    assert_eq!(capture, None);
    let logged = String::from_utf8(logged.0.lock().unwrap().clone()).unwrap();
    assert!(logged.is_empty(), "{logged}");
}

/// The Relais de transcript on the daemon's end: a delta that follows the
/// mirror's length is added to it, any other is refused with that length, a
/// restart replaces the file; every one is answered.
#[tokio::test(flavor = "multi_thread")]
async fn a_transcript_delta_is_added_to_the_mirror_only_where_it_follows_its_length() {
    use crate::adapters::files::gzip;
    use crate::domain::contract::{TranscriptDelta, TranscriptLength};

    let run = "20261130-000009-abc0009";
    let w = world();
    assigned(&w, run);
    let registry = w.registry.clone();
    tokio::task::spawn_blocking(move || {
        let _ = registry.inventory(&[(AttemptKey::new(run, "n", 1, 1), "s".into())]);
    })
    .await
    .unwrap();
    let hello = w.end.requests.lock().unwrap().iter().find_map(|r| match r {
        RunnerRequest::Hello(h) => Some(h.clone()),
        _ => None,
    });
    assert_eq!(
        hello.unwrap().revision,
        crate::domain::contract::PROTOCOL_REVISION,
        "the daemon says it takes the relay"
    );

    let key = AttemptKey::new(run, "n", 1, 1);
    let delta = |offset: u64, restart: bool, text: &str, file: &str| {
        FromRunner::TranscriptDelta(TranscriptDelta {
            key: key.clone(),
            harness: "claude".into(),
            working_dir: PathBuf::from(format!("/runner/{run}/.pdo/runs/{run}/worktree")),
            file: file.into(),
            offset,
            restart,
            gzip: gzip(text.as_bytes()),
        })
    };
    let mirrored = w
        .repo
        .path()
        .join(".pdo/runs")
        .join(run)
        .join("transcripts")
        .join(pdo_harness::domain::claude_transcript::encode_working_dir(
            &w.repo.path().join(format!(".pdo/runs/{run}/worktree")),
        ))
        .join("sid.jsonl");
    let answers = |w: &World| -> Vec<TranscriptLength> {
        w.end
            .others
            .lock()
            .unwrap()
            .iter()
            .filter_map(|m| match m {
                ToRunner::TranscriptLength(l) => Some(l.clone()),
                _ => None,
            })
            .collect()
    };

    w.end.send_from_runner(delta(0, false, "a\n", "sid.jsonl"));
    assert_eq!(std::fs::read_to_string(&mirrored).unwrap(), "a\n");
    w.end.send_from_runner(delta(2, false, "b\n", "sid.jsonl"));
    // The same delta again changes nothing: idempotent.
    w.end.send_from_runner(delta(2, false, "b\n", "sid.jsonl"));
    w.end.send_from_runner(delta(9, false, "z\n", "sid.jsonl"));
    assert_eq!(std::fs::read_to_string(&mirrored).unwrap(), "a\nb\n");
    let got: Vec<(u64, bool)> = answers(&w).iter().map(|l| (l.length, l.accepted)).collect();
    assert_eq!(got, vec![(2, true), (4, true), (4, false), (4, false)]);

    w.end.send_from_runner(delta(0, true, "new\n", "sid.jsonl"));
    assert_eq!(std::fs::read_to_string(&mirrored).unwrap(), "new\n");
    let last = answers(&w).pop().unwrap();
    assert!(
        last.accepted && last.restart && last.length == 4,
        "{last:?}"
    );

    // A file outside its conversation directory is left out, unanswered.
    w.end
        .send_from_runner(delta(0, false, "evil", "../../escape.jsonl"));
    assert_eq!(answers(&w).len(), 5);
    assert!(!mirrored
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("escape.jsonl")
        .exists());
}
