//! The first start after the update (CORE-748): what a daemon before the Runs
//! de session held outside any Run is stopped, and what is left of it reads and
//! relaunches. The records and the folders are on disk, as that daemon wrote
//! them.

use std::path::Path;
use std::sync::Arc;

use pdo_extension_api::{
    EndReason, HostedConfig, HostedRefusal, HostedSessionChanged, HostedState, OpenSession,
    SessionEvent,
};
use pdo_kernel::Actor;
use pdo_session::adapters::hosted_store::FsHostedStore;
use pdo_session::application::hosted::HostedStore;
use pdo_session::application::support::{ResolvedAgent, Support};
use pdo_session::domain::hosted::{HostedRecord, HostedSessionEventKind};
use pdo_session::domain::names::{manager_session_name, node_session_name, shell_session_name};
use serde_json::{json, Value};

use crate::fake_support::Around;
use crate::fakes::{FakeTmux, Host};
use crate::hosted::{alice, bob, World, EXT};

const WORKS: &str = "pdo-hosted-00000000000a";
const WAITS: &str = "pdo-hosted-00000000000b";
const GONE: &str = "pdo-hosted-00000000000c";
const ABSENT: &str = "pdo-hosted-00000000000d";

/// The running session `id`, `open`ed by Alice through `extension`.
fn running(id: &str, extension: &str, open: OpenSession) -> HostedRecord {
    let mut record = HostedRecord::opening(id, extension, &open, Path::new("/home/me"), id);
    record.opened_by(&alice(), "t");
    record.run("t");
    record
}

/// A daemon that starts over the records in `home`, its tmux holding `alive`.
fn start(home: &Path, alive: &[&str]) -> World {
    let store = Arc::new(FsHostedStore::new(home));
    World::over(store, FakeTmux::with_sessions(alive), Host::allowing())
}

/// `home` as the earlier version left it with `records`.
fn left(home: &Path, records: &[HostedRecord]) -> FsHostedStore {
    let store = FsHostedStore::new(home);
    for record in records {
        store.save(record).unwrap();
    }
    store
}

/// Every file under `dir` with its content: what a start that changes nothing
/// leaves the same.
fn files(dir: &Path) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        match entry.path().is_dir() {
            true => found.extend(files(&entry.path())),
            false => found.push((
                entry.path().display().to_string(),
                std::fs::read_to_string(entry.path()).unwrap(),
            )),
        }
    }
    found.sort();
    found
}

#[test]
fn the_open_sessions_are_stopped_once_and_keep_what_they_were() {
    let home = tempfile::tempdir().unwrap();
    let mut works = running(
        WORKS,
        EXT,
        OpenSession::agent("works")
            .in_project("p1")
            .with_config(HostedConfig::default().with_model("opus")),
    );
    works.zoom(150, "t").unwrap();
    let mut waits = running(WAITS, EXT, OpenSession::agent("waits"));
    waits.await_user(Some("Which DB?".into()), "t");
    let gone = running(GONE, EXT, OpenSession::shell("gone"));
    let absent = running(ABSENT, "uninstalled", OpenSession::agent("absent"));
    left(home.path(), &[works.clone(), waits, gone, absent]);

    let w = start(home.path(), &[WORKS, WAITS, ABSENT]);
    w.hosted.stop_former();

    let mut killed = w.tmux.killed.lock().unwrap().clone();
    killed.sort();
    assert_eq!(killed, [WORKS, WAITS, ABSENT]);
    let (was, now) = (works.session, w.session("works"));
    assert_eq!(now.state, HostedState::Ended);
    assert_eq!(now.end_reason, Some(EndReason::Terminated));
    assert_eq!(
        (now.key, now.project, now.config, now.terminal_zoom),
        (was.key, was.project, was.config, was.terminal_zoom)
    );
    assert_eq!(now.started_by, Some(alice()));
    assert_eq!(w.session("waits").end_reason, Some(EndReason::Terminated));
    assert_eq!(w.session("waits").wait_message, None);
    assert_eq!(w.session("gone").end_reason, Some(EndReason::Exited));
    let registry = w.hosted.registry();
    let of_absent = registry.find("uninstalled", "absent").unwrap();
    assert_eq!(of_absent.session.end_reason, Some(EndReason::Terminated));
    let journal = registry.by_id(WORKS).unwrap().journal;
    let last = journal.last().unwrap();
    assert_eq!(last.kind, HostedSessionEventKind::Terminated);
    assert_eq!(last.by, None);
    let why = last.message.as_deref().unwrap();
    assert!(why.contains("update"), "{why}");

    // The extensions hear each end, as of any session: its state, then its
    // process, with who started it.
    w.ledger.reconcile();
    let events = w.host.events();
    let changed = events
        .iter()
        .filter_map(|(_, e)| HostedSessionChanged::from_event(e))
        .filter(|change| change.session.state == HostedState::Ended)
        .count();
    assert_eq!(changed, 4);
    let ended: Vec<&Value> = events
        .iter()
        .map(|(_, e)| e)
        .filter(|e| SessionEvent::from_event(e).is_some())
        .collect();
    assert_eq!(ended.len(), 3, "{ended:?}");
    assert!(
        ended.iter().all(|e| e["actor"]["id"] == "alice"),
        "{ended:?}"
    );

    // A second start finds nothing to do, even for a session of the same name.
    let before = files(home.path());
    let w = start(home.path(), &[]);
    w.hosted.stop_former();
    assert!(w.tmux.killed.lock().unwrap().is_empty());
    assert!(w.host.events().is_empty());
    assert_eq!(files(home.path()), before);
}

#[test]
fn an_ended_session_whose_process_stayed_loses_it_and_keeps_its_end() {
    let home = tempfile::tempdir().unwrap();
    let mut ended = running(WORKS, EXT, OpenSession::agent("a"));
    ended.end(EndReason::Exited, "t2");
    left(home.path(), &[ended.clone()]);
    let w = start(home.path(), &[WORKS]);
    w.hosted.stop_former();
    assert!(!w.tmux.has(WORKS));
    assert_eq!(w.session("a"), ended.session);
}

#[test]
fn an_empty_home_is_left_empty() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().join("hosted");
    let w = start(&root, &[]);
    w.hosted.stop_former();
    assert!(!root.exists());
    assert!(w.host.events().is_empty());
}

/// The sessions of the Runs are not the earlier version's, even when a record
/// claims the name of one.
#[test]
fn no_session_of_a_run_is_stopped() {
    let run = "20260506-143000-a3f1b2c";
    let node = node_session_name(run, "solo", 1);
    let others = [
        node.clone(),
        manager_session_name(run),
        shell_session_name(run),
        pdo_session::domain::names::session_run_session_name(run),
        "pdo-hosted-1".into(),
        "mine".into(),
    ];
    let home = tempfile::tempdir().unwrap();
    left(
        home.path(),
        &[
            running(&node, EXT, OpenSession::agent("claims")),
            running(WORKS, EXT, OpenSession::agent("works")),
        ],
    );
    let mut alive: Vec<&str> = others.iter().map(String::as_str).collect();
    alive.push(WORKS);
    let w = start(home.path(), &alive);
    w.hosted.stop_former();
    assert_eq!(*w.tmux.killed.lock().unwrap(), [WORKS]);
    for name in &others {
        assert!(w.tmux.has(name), "{name}");
    }
    assert!(!w.session("claims").state.is_live());

    let around = Around::new(Host::allowing());
    for name in &others {
        let mut sessions = around.tmux.sessions.lock().unwrap();
        sessions.insert(name.clone(), String::new());
    }
    support(&around).close_former();
    assert!(around.tmux.killed.lock().unwrap().is_empty());
}

/// A daemon nested in a session of another shares its home: the open sessions
/// there are the other's.
#[test]
fn a_nested_daemon_leaves_the_open_sessions_to_the_one_that_holds_them() {
    let home = tempfile::tempdir().unwrap();
    let mut ended = running(WAITS, EXT, OpenSession::agent("ended"));
    ended.end(EndReason::Exited, "t2");
    left(
        home.path(),
        &[running(WORKS, EXT, OpenSession::agent("open")), ended],
    );
    std::fs::create_dir(home.path().join(GONE)).unwrap();
    let before = files(home.path());
    let w = start(home.path(), &[]);
    w.hosted.leave_former();
    assert!(w.hosted.registry().find(EXT, "open").is_none());
    assert_eq!(w.session("ended").state, HostedState::Ended);
    assert_eq!(files(home.path()), before);
    assert!(home.path().join(GONE).exists());
}

#[tokio::test]
async fn a_stopped_session_relaunches_as_a_run_under_its_key() {
    let home = tempfile::tempdir().unwrap();
    let open = OpenSession::agent("a")
        .in_project("p1")
        .with_config(HostedConfig::default().with_model("opus"));
    let mut record = running(WORKS, EXT, open);
    record.zoom(150, "t").unwrap();
    record.conversation_id = Some("c1".into());
    let shell = running(WAITS, EXT, OpenSession::shell("sh"));
    let store = left(home.path(), &[record, shell]);
    let w = start(home.path(), &[WORKS, WAITS]);
    w.hosted.stop_former();

    *w.runs.refuse_next.lock().unwrap() = Some(HostedRefusal::new(409, "no"));
    let refused = w.hosted.relaunch(EXT, &bob(), "a").await.unwrap_err();
    assert_eq!(refused.message, "no");
    assert_eq!(w.session("a").id, WORKS, "it stays as it was");
    // And is said again: a Run that does not start shows under its key first.
    let said = w.host.events();
    let said = HostedSessionChanged::from_event(&said.last().unwrap().1).unwrap();
    assert_eq!(said.session, w.session("a"));

    let taken = w.hosted.relaunch(EXT, &bob(), "a").await.unwrap();
    assert!(taken.run_id.is_some());
    assert_eq!(taken.state, HostedState::Running);
    assert_eq!(taken.started_by, Some(bob()));
    assert_eq!(taken.config.model.as_deref(), Some("opus"));
    assert_eq!(taken.project.as_deref(), Some("p1"));
    assert_eq!(taken.terminal_zoom, 150);
    let registry = w.hosted.registry();
    assert_eq!(registry.by_id(&taken.id).unwrap().conversation_id, None);
    assert!(registry.by_id(WORKS).is_none());
    assert!(!store.state_dir(WORKS).exists());

    let refused = w.hosted.relaunch(EXT, &bob(), "sh").await.unwrap_err();
    assert_eq!(refused.status, 400, "{refused}");
    assert!(refused.message.contains("shell"), "{refused}");
    w.hosted.forget(EXT, &bob(), "sh").await.unwrap();
    assert!(store.load().is_empty());
}

/// It is no session in progress: nothing reaches it but what an ended one
/// answers.
#[tokio::test]
async fn a_stopped_session_is_read_configured_zoomed_and_forgotten() {
    let home = tempfile::tempdir().unwrap();
    let store = left(home.path(), &[running(WORKS, EXT, OpenSession::agent("a"))]);
    let live = store.state_dir(WORKS).join("live");
    std::fs::create_dir(&live).unwrap();
    std::fs::write(live.join("plan.md"), "# Plan").unwrap();
    let w = start(home.path(), &[WORKS]);
    w.hosted.stop_former();

    assert_eq!(
        w.hosted.live_artifact(EXT, "a", "plan.md").unwrap(),
        b"# Plan"
    );
    let config = HostedConfig::default().with_model("opus");
    w.hosted.configure(EXT, &bob(), "a", config).await.unwrap();
    w.hosted.zoom(EXT, &bob(), "a", 75).await.unwrap();
    let stored = store.load().remove(0).session;
    assert_eq!(stored.config.model.as_deref(), Some("opus"));
    assert_eq!(stored.terminal_zoom, 75);

    let ended = w.hosted.terminate(EXT, &bob(), "a").await.unwrap();
    assert_eq!(ended.end_reason, Some(EndReason::Terminated));
    assert!(w.hosted.declare_wait(&bob(), WORKS, None).await.is_err());
    assert_eq!(w.hosted.lift_wait(&bob(), WORKS).await, Ok(false));
    assert!(w.hosted.reconcile().is_empty(), "no Run is told");
    w.hosted.forget(EXT, &bob(), "a").await.unwrap();
    assert!(!store.state_dir(WORKS).exists());
}

/// The choices resolve to nothing: no agent opens in these tests.
struct NoAgents;

impl pdo_session::application::support::SupportAgents for NoAgents {
    fn resolve<'a>(
        &'a self,
        _choice: &'a pdo_harness::domain::agent_choice::AgentChoice,
    ) -> pdo_session::application::ports::BoxFuture<
        'a,
        Result<ResolvedAgent, pdo_session::application::support::ChoiceRefusal>,
    > {
        Box::pin(async { Err(pdo_session::application::support::ChoiceRefusal::Inherit) })
    }

    fn installed(&self, _harness: &pdo_harness::registry::HarnessDescriptor) -> bool {
        false
    }
}

fn support(around: &Around) -> Support {
    around.support(Arc::new(NoAgents))
}

const OPERATOR: &str = "pdo-support-operator";

/// The working folder the earlier version gave the agent of the operator, with
/// the record it wrote.
fn support_folder(around: &Around) -> std::path::PathBuf {
    let dir = around.root.path().join("support").join(OPERATOR);
    std::fs::create_dir_all(dir.join(".agents/skills/pdo")).unwrap();
    std::fs::create_dir_all(dir.join(".claude/skills")).unwrap();
    std::os::unix::fs::symlink("../../.agents/skills/pdo", dir.join(".claude/skills/pdo")).unwrap();
    for file in [
        "AGENTS.md",
        "CLAUDE.md",
        "question.md",
        ".agents/skills/pdo/SKILL.md",
    ] {
        std::fs::write(dir.join(file), "x").unwrap();
    }
    let record = json!({
        "agent": {
            "choice": { "mode": "custom", "harness": "claude" },
            "label": "Custom",
            "harness": "claude",
            "opened_at": "2026-12-30T10:00:00Z",
        },
        "last_choice": { "mode": "custom", "harness": "claude" },
    });
    std::fs::write(dir.join(".support.json"), record.to_string()).unwrap();
    dir
}

#[tokio::test]
async fn the_support_agents_are_closed_once_and_their_last_choice_stays() {
    let around = Around::new(Host::allowing());
    let dir = support_folder(&around);
    std::fs::write(dir.join("notes.md"), "mine").unwrap();
    let other = "pdo-support-a0123456789abcdef";
    for name in [OPERATOR, other] {
        let mut sessions = around.tmux.sessions.lock().unwrap();
        sessions.insert(name.into(), String::new());
    }
    let uc = support(&around);
    uc.close_former();

    let mut killed = around.tmux.killed.lock().unwrap().clone();
    killed.sort();
    assert_eq!(killed, [other, OPERATOR]);
    let status = uc.status(&Actor::LocalOperator).await;
    assert!(!status.alive);
    let choice = serde_json::to_value(status.last_choice.unwrap()).unwrap();
    assert_eq!(choice["harness"], "claude", "the next opening proposes it");
    let mut left: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, [".support.json", "notes.md"]);
    around.ledger.reconcile();
    let ended = around.host.events();
    assert_eq!(ended.len(), 2, "{ended:?}");

    let before = files(around.root.path());
    uc.close_former();
    assert_eq!(around.tmux.killed.lock().unwrap().len(), 2);
    assert_eq!(files(around.root.path()), before);
}

/// Its agent worked there: a link it laid leads elsewhere, and what it leads to
/// is not ours.
#[test]
fn tidying_a_support_folder_follows_no_link() {
    let around = Around::new(Host::allowing());
    let root = around.root.path().join("support");
    let elsewhere = around.root.path().join("elsewhere");
    std::fs::create_dir_all(elsewhere.join("skills/mine")).unwrap();
    std::fs::write(elsewhere.join("AGENTS.md"), "mine").unwrap();
    let before = files(&elsewhere);

    let dir = root.join("pdo-support-a0123456789abcdef");
    std::fs::create_dir_all(&dir).unwrap();
    let link = |to: &Path, at: &Path| std::os::unix::fs::symlink(to, at).unwrap();
    link(&elsewhere, &dir.join(".claude"));
    link(&elsewhere.join("AGENTS.md"), &dir.join("CLAUDE.md"));
    // A folder that is itself a link, and one that is not an agent's.
    link(&elsewhere, &root.join(OPERATOR));
    std::fs::create_dir(root.join("pdo-support-notes")).unwrap();
    std::fs::write(root.join("pdo-support-notes/AGENTS.md"), "x").unwrap();
    // Nothing remembered, nothing of its person's: the folder goes whole.
    let empty = root.join("pdo-support-a00000000000000ff");
    std::fs::create_dir(&empty).unwrap();
    std::fs::write(empty.join("AGENTS.md"), "x").unwrap();

    support(&around).close_former();
    assert_eq!(files(&elsewhere), before);
    assert!(elsewhere.join("skills/mine").exists());
    assert!(!dir.join("CLAUDE.md").exists());
    assert!(dir.join(".claude").exists(), "its person's");
    assert!(root.join(OPERATOR).exists());
    assert!(root.join("pdo-support-notes/AGENTS.md").exists());
    assert!(!empty.exists());
}
