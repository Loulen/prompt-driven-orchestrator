//! The Agent de support on a Runner an extension provides, against the real
//! daemon and a real `pdo runner`:
//!
//! - it opens there though every Runner is full: its Affectation says it holds
//!   no place; its instructions, its skills and the core's code are there;
//! - idle, it is set aside, and the next question resumes its conversation;
//! - no Runner taking it, it is refused with the provider's reason, before and
//!   at its opening, and as it resumes.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use pdo::extension_api::AssignmentRefusal;
use serde_json::{json, Value};

use crate::common::TestDaemon;
use crate::hosted_sessions::{delete_as, get_as, post_as};
use crate::provided_runner::{run_state, Fixture};
use crate::provided_runner_resume_point::until;
use crate::session_runs::press;
use crate::session_runs_on_runner::{speaks, SHELL};
use crate::support_agent::slow_harness;
use crate::support_agent_sources::{origin, tag};
use crate::test_extension::runners::{
    sessions_under, Answer, RunnerSetup, REFUSAL_CODE, RUNNER, RUNNER_NAME,
};
use crate::test_extension::{Refusal, TestExtension, SKILL_NAME};

const SUPPORT: &str = "/sessions/support";

/// The local operator, whom the test extension leaves to the core: what an
/// agent types on the Runner is asked as them, no token naming who opened it.
const OPERATOR: &str = "";

/// A daemon whose Runs go to the Runner of the test extension, and whose core's
/// code is a repository under its root.
async fn fixture() -> Fixture {
    fixture_running(SHELL.into()).await
}

/// The same, whose every agent runs `tail`.
async fn fixture_running(tail: String) -> Fixture {
    crate::common::ensure_pdo_on_path();
    let (extension, control) = TestExtension::new(Refusal::Nothing);
    let daemon = TestDaemon::spawn_configured(
        |root| {
            std::fs::create_dir_all(root.join("core"))?;
            origin(&root.join("core"), Some(&tag()));
            Ok(())
        },
        move |root, config| {
            config.sandbox_home_override = Some(root.join("home"));
            config.core_source_url = Some(format!("file://{}", root.join("core").display()));
            pdo::compose(config, extension.boxed(), None).unwrap();
        },
    )
    .await
    .unwrap();
    let mut setup = RunnerSetup::under(daemon.repo_root());
    setup.tmux_cmd = Some(tail);
    setup.completion_wait_ms = 1_500;
    control.runners.enable(setup);
    Fixture { daemon, control }
}

fn claude() -> Value {
    json!({ "mode": "custom", "harness": "claude" })
}

async fn open(f: &Fixture, who: &str, question: &str) -> (u16, Value) {
    let body = json!({ "choice": claude(), "question": question });
    post_as(&f.daemon.url(), SUPPORT, who, Some(body)).await
}

/// The agent of `who`, once `check` holds of it.
async fn agent_when(f: &Fixture, who: &str, check: impl Fn(&Value) -> bool) -> Value {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let (_, status) = get_as(&f.daemon.url(), SUPPORT, who).await;
        if check(&status) {
            return status;
        }
        assert!(Instant::now() < deadline, "never came: {status:#}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn ready(f: &Fixture, who: &str) -> Value {
    agent_when(f, who, |s| s["phase"] == "ready").await
}

/// An agent is idle after a second without a question.
async fn idle_after_a_second(f: &Fixture) {
    let settled = reqwest::Client::new()
        .put(format!("{}/settings", f.daemon.url()))
        .json(&json!({ "support_idle_timeout_secs": 1 }))
        .send()
        .await
        .unwrap();
    assert_eq!(settled.status(), 200);
}

/// The folder its agent works in, on its Runner.
async fn folder(f: &Fixture, run_id: &str) -> PathBuf {
    let run = run_state(&f.daemon, run_id).await;
    let workspace = run["runner_workspace"].as_str();
    Path::new(workspace.unwrap_or_else(|| panic!("{run:#}"))).join("work")
}

/// The first message its agent reads, in the file `name` of its Run.
async fn first_message(folder: &Path, name: &str) -> String {
    let path = folder.join(".pdo/prompts").join(name);
    until("its first message", Duration::from_secs(10), || {
        path.is_file()
    })
    .await;
    std::fs::read_to_string(path).unwrap()
}

#[tokio::test]
async fn it_opens_on_a_full_runner_with_its_instructions_its_skills_and_the_core_code() {
    let f = fixture().await;
    let url = f.daemon.url();
    f.control.runners.answer(Answer::Wait);

    let check = Some(json!({ "choice": claude() }));
    let (status, checked) = post_as(&url, "/sessions/support/check", OPERATOR, check).await;
    assert_eq!(status, 200, "{checked}");
    assert_eq!(checked["refusal"], Value::Null, "{checked}");
    let (_, closed) = get_as(&url, SUPPORT, OPERATOR).await;
    assert_eq!(closed["alive"], false, "nothing was opened: {closed}");
    assert_eq!(closed["runners_provided"], true, "{closed}");

    let (status, opened) = open(&f, OPERATOR, "which Runs are in progress?").await;
    assert_eq!(status, 201, "{opened}");
    assert_eq!(opened["last_question"], "which Runs are in progress?");
    let agent = ready(&f, OPERATOR).await;
    assert_eq!(agent["runner"], RUNNER_NAME, "{agent:#}");
    let run_id = agent["run_id"].as_str().unwrap();
    let run = run_state(&f.daemon, run_id).await;
    assert_eq!(run["runner"], RUNNER, "{run:#}");
    let asked = f.control.runners.requests().pop().unwrap();
    assert!(asked.holds_no_place && asked.session, "{asked:?}");
    assert!(
        asked.without_repository && asked.project_id.is_none(),
        "{asked:?}"
    );
    assert!(!asked.waiting, "{asked:?}");
    assert_eq!(asked.harness.as_deref(), Some("claude"));
    assert_eq!(f.daemon.get_json("/sessions").await["live"], 0);

    let folder = folder(&f, run_id).await;
    assert!(folder.starts_with(f.daemon.repo_root().join("runner-root")));
    let instructions = std::fs::read_to_string(folder.join("AGENTS.md")).unwrap();
    assert!(
        instructions.contains("`pdo support source`"),
        "{instructions}"
    );
    assert!(
        instructions.contains(&format!("`{SKILL_NAME}`")),
        "{instructions}"
    );
    let claude_md = std::fs::read_to_string(folder.join("CLAUDE.md")).unwrap();
    assert!(claude_md.contains("@AGENTS.md"), "{claude_md}");
    for skills in [".agents/skills", ".claude/skills"] {
        let skill = folder.join(skills).join(SKILL_NAME).join("SKILL.md");
        assert!(skill.is_file(), "{}", skill.display());
    }

    // The core's code is cloned where the agent reads it.
    let terminal = agent["terminal"].as_str().unwrap();
    press(
        &f.daemon,
        terminal,
        b"pdo support source > source.txt 2>&1; touch said\r",
    )
    .await;
    until("its answer", Duration::from_secs(30), || {
        folder.join("said").exists()
    })
    .await;
    let said = std::fs::read_to_string(folder.join("source.txt")).unwrap();
    let source = PathBuf::from(said.trim_end());
    assert!(
        source.starts_with(f.daemon.repo_root().join("runner-home")),
        "{said}"
    );
    assert!(source.join("public_url.rs").is_file(), "{said}");

    // The list hides it, its filter shows it.
    let listed = |runs: Value| runs.to_string().contains(run_id);
    assert!(!listed(get_as(&url, "/runs", OPERATOR).await.1));
    assert!(listed(
        get_as(&url, "/runs?sessions=shown", OPERATOR).await.1
    ));

    let (status, closed) = delete_as(&url, SUPPORT, OPERATOR).await;
    assert_eq!(status, 200, "{closed}");
    assert_eq!(closed["alive"], false, "{closed}");
    let (servers, root) = (
        f.control.runners.tmux_tmpdir().unwrap(),
        f.daemon.repo_root().join("runner-root"),
    );
    until("its session stopped", Duration::from_secs(20), || {
        sessions_under(&servers, &root).is_empty()
    })
    .await;
}

#[tokio::test]
async fn idle_it_is_set_aside_and_a_question_resumes_its_conversation() {
    let f = fixture().await;
    let url = f.daemon.url();
    let (status, opened) = open(&f, "alice", "first").await;
    assert_eq!(status, 201, "{opened}");
    let agent = ready(&f, "alice").await;
    let run_id = agent["run_id"].as_str().unwrap();
    let before = folder(&f, run_id).await;
    speaks(&f, run_id, &before).await;
    let terminal = agent["terminal"].as_str().unwrap();
    press(&f.daemon, terminal, b"pdo wait-user --turn-ended\r").await;

    idle_after_a_second(&f).await;
    let aside = agent_when(&f, "alice", |s| s["phase"] == "set_aside").await;
    assert_eq!(aside["alive"], true, "{aside:#}");
    assert_eq!(aside["still_there"], Value::Null, "{aside:#}");
    assert_eq!(aside["set_aside"]["idle_secs"], 1, "{aside:#}");
    assert_eq!(aside["set_aside"]["refusal"], Value::Null, "{aside:#}");
    let forgotten = f.control.runners.forgotten();
    assert!(forgotten.contains(&run_id.to_string()), "its Runner let go");

    // Nobody can carry it: it stays set aside, and says why.
    let refusal = AssignmentRefusal::new(REFUSAL_CODE, "No Runner is connected");
    f.control.runners.answer(Answer::Refuse(refusal));
    let question = json!({ "question": "and now?" });
    let (status, refused) = post_as(
        &url,
        "/sessions/support/ask",
        "alice",
        Some(question.clone()),
    )
    .await;
    assert_eq!(status, 409, "{refused}");
    assert_eq!(refused["error"], "support_agent_not_resumed", "{refused}");
    let said = refused["message"].as_str().unwrap();
    assert!(said.contains("No Runner is connected"), "{said}");
    let (_, still) = get_as(&url, SUPPORT, "alice").await;
    assert_eq!(still["phase"], "set_aside", "{still:#}");
    let why = still["set_aside"]["refusal"].as_str().unwrap_or_default();
    assert!(why.contains("No Runner is connected"), "{still:#}");

    // Full, its Runner takes it back: it holds no place.
    f.control.runners.answer(Answer::Wait);
    let (status, asked) = post_as(&url, "/sessions/support/ask", "alice", Some(question)).await;
    assert_eq!(status, 200, "{asked}");
    let back = agent_when(&f, "alice", |s| s["phase"] == "ready").await;
    assert_eq!(back["run_id"], run_id, "the same Run: {back:#}");
    assert_eq!(back["last_question"], "and now?", "{back:#}");
    let request = f.control.runners.requests().pop().unwrap();
    assert!(request.holds_no_place, "{request:?}");
    let previous = request.previous_runner.as_ref().map(|r| r.as_str());
    assert_eq!(previous, Some(RUNNER));

    let there = folder(&f, run_id).await;
    let read = first_message(&there, "__session__-iter-1.resume.md").await;
    assert!(read.ends_with("and now?"), "{read}");
    assert!(there.join("AGENTS.md").is_file(), "its instructions again");
    let conversation = f.daemon.pinned_session_id(run_id, "__session__").await;
    let events = f.daemon.get_json(&format!("/runs/{run_id}/events")).await;
    assert!(
        events.to_string().contains("node_resumed") || events.to_string().contains(&conversation),
        "it goes on with its conversation: {events:#}"
    );

    // While it answers, Resume leaves it as it is; set aside again, it is enough.
    let (status, same) = post_as(&url, "/sessions/support/resume", "alice", None).await;
    assert_eq!((status, &same["phase"]), (200, &json!("ready")), "{same}");
    press(&f.daemon, terminal, b"pdo wait-user --turn-ended\r").await;
    agent_when(&f, "alice", |s| s["phase"] == "set_aside").await;
    let (status, resumed) = post_as(&url, "/sessions/support/resume", "alice", None).await;
    assert_eq!(status, 200, "{resumed}");
    // Asked twice: the second finds it resuming, or back.
    let (status, again) = post_as(&url, "/sessions/support/resume", "alice", None).await;
    assert_eq!(status, 200, "{again}");
    let back = agent_when(&f, "alice", |s| s["phase"] == "ready").await;
    assert_eq!(back["run_id"], run_id, "{back:#}");
}

#[tokio::test]
async fn two_questions_asked_at_once_of_one_set_aside_both_reach_it() {
    let outside = tempfile::tempdir().unwrap();
    let received = outside.path().join("received");
    let f = fixture_running(slow_harness(&received)).await;
    let url = f.daemon.url();
    let (status, opened) = open(&f, "alice", "first").await;
    assert_eq!(status, 201, "{opened}");
    let agent = ready(&f, "alice").await;
    let run_id = agent["run_id"].as_str().unwrap();
    let before = folder(&f, run_id).await;
    speaks(&f, run_id, &before).await;
    idle_after_a_second(&f).await;

    let ask = |question: &'static str| {
        let body = json!({ "question": question });
        post_as(&url, "/sessions/support/ask", "alice", Some(body))
    };
    let (status, asked) = ask("which Runs wait?").await;
    assert_eq!(status, 200, "{asked}");
    // Its turn ended as soon as it read it: it is set aside all the same.
    agent_when(&f, "alice", |s| s["phase"] == "set_aside").await;

    let (one, other) = tokio::join!(ask("since when?"), ask("on which Runner?"));
    assert_eq!((one.0, other.0), (200, 200), "{one:?} {other:?}");
    let there = folder(&f, run_id).await;
    let read = first_message(&there, "__session__-iter-1.resume.md").await;
    let typed = std::fs::read_to_string(&received).unwrap();
    let said = format!("{typed}{read}");
    for question in ["since when?", "on which Runner?"] {
        assert_eq!(said.matches(question).count(), 1, "{question}: {said}");
    }
}

#[tokio::test]
async fn nobody_to_carry_it_it_is_refused_with_the_reason_and_nothing_opens() {
    let f = fixture().await;
    let url = f.daemon.url();
    let refusal = AssignmentRefusal::new(REFUSAL_CODE, "No Runner is connected")
        .with_remedy("It opens again once a Runner is back.");
    f.control.runners.answer(Answer::Refuse(refusal));

    let expected = json!({
        "code": REFUSAL_CODE,
        "harness": "claude",
        "reason": "No Runner is connected",
        "remedy": "It opens again once a Runner is back.",
    });
    let check = Some(json!({ "choice": claude() }));
    let (status, checked) = post_as(&url, "/sessions/support/check", "alice", check).await;
    assert_eq!(status, 200, "{checked}");
    assert_eq!(checked["refusal"], expected, "{checked}");

    let (status, refused) = open(&f, "alice", "hello?").await;
    assert_eq!(status, 409, "{refused}");
    assert_eq!(refused["error"], "support_agent_refused", "{refused}");
    assert_eq!(refused["refusal"], expected, "{refused}");
    let (_, after) = get_as(&url, SUPPORT, "alice").await;
    assert_eq!(after["alive"], false, "{after}");
    let (_, runs) = get_as(&url, "/runs?sessions=shown", "alice").await;
    assert_eq!(runs, json!([]), "no Run was left behind");
}
