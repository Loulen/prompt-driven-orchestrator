//! A harness blocked on a dialog at start (CORE-400): the node's terminal
//! shows the dialog of the managed settings, the node turns « Awaiting you »
//! within seconds with the cause `harness_dialog` and the banner's words; the
//! answer takes the dialog off the screen, the node resumes and completes. On
//! the embedded Runner and on a Runner an extension provides; a node without
//! a dialog is not affected. The answer that exits the harness (« 2 ») fails
//! the node and parks the Run, saying what was asked.
//!
//! CORE-553: a question Claude Code asks while its agent works (« Do you want to
//! proceed? ») declares the wait each time it stays on the screen, never while
//! it counts down to its own refusal.
//!
//! CORE-406: the watch is an observation, not a cleanup, so a nested daemon
//! (`PDO_DAEMON_NO_CLEANUP=1`, the throwaway daemon of an agentic test) runs
//! it too.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::common::{ensure_pdo_on_path, TestDaemon};
use crate::provided_runner::{
    agent_fixture, create_run, events, nested_agent_fixture, seed, wait_for, AGENT_YAML,
};

/// Within seconds of the dialog on screen: under the liveness sweep's 30 s.
const WITHIN_SECONDS: Duration = Duration::from_secs(15);

/// How long a session may take to show its dialog: a provided Runner starts
/// its process, clones the Run and launches the session first, slow on a
/// loaded machine.
const UNTIL_SHOWN: Duration = Duration::from_secs(60);

/// The file an agent of this suite writes as it shows its dialog, next to
/// `answer`: the « within seconds » count from there.
fn shown(answer: &Path) -> PathBuf {
    answer.with_file_name("shown")
}

/// Until the agent of `answer` shows its dialog.
async fn until_shown(answer: &Path) {
    let shown = shown(answer);
    let deadline = Instant::now() + UNTIL_SHOWN;
    while !shown.exists() {
        assert!(Instant::now() < deadline, "the dialog was never shown");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// The file that lets an agent of this suite end its work, next to `answer`:
/// written once the node was seen resumed.
fn finish(answer: &Path) -> PathBuf {
    answer.with_file_name("finish")
}

/// A dialog an agent of this suite shows, and what PDO says of it.
struct Dialog {
    /// The shell command that draws it.
    draws: &'static str,
    id: &'static str,
    text: &'static str,
    summary: &'static str,
}

const MANAGED_SETTINGS: Dialog = Dialog {
    draws: "printf 'Managed settings\\nOnly accept if you trust your organization'\"'\"'s IT administration.\\n\
            \\n 1. Yes, I trust these settings\\n 2. No, exit Claude Code\\n'",
    id: "managed_settings",
    text: "Trust your organization's managed settings? Answer 1 (yes) or 2 (exit) in the terminal",
    summary: "Claude Code asks to trust your organization's managed settings",
};

/// The screen of Claude Code 2.1.358 in a repository it never saw (CORE-739).
const TRUST_REPOSITORY: Dialog = Dialog {
    draws: concat!(
        "cat '",
        env!("CARGO_MANIFEST_DIR"),
        "/../pdo-harness/tests/fixtures/dialogs/claude-2.1.358-trust-repository.txt'"
    ),
    id: "repository_trust",
    text: "Trust this repository? Choose « Yes, I trust this repository » in the terminal: the \
           cursor starts on « No, exit »",
    summary: "Claude Code asks whether you trust the Run's repository",
};

/// The older screen of the same question, Claude Code 2.1.333.
const QUICK_SAFETY_CHECK: Dialog = Dialog {
    draws: concat!(
        "cat '",
        env!("CARGO_MANIFEST_DIR"),
        "/../pdo-harness/tests/fixtures/dialogs/claude-2.1.333-quick-safety-check.txt'"
    ),
    id: "folder_trust",
    text: "Trust this folder? Choose « Yes, I trust this folder » in the terminal: the cursor may \
           start on « No, exit »",
    summary: "Claude Code asks whether you trust the Run's folder",
};

/// An agent that shows `dialog`, waits for `answer` to exist (the person's
/// answer), scrolls the dialog off its screen, then completes once told to
/// ([`finish`]).
fn dialog_agent(dialog: &Dialog, answer: &Path) -> String {
    format!(
        "touch {shown}; {draws}; \
         while [ ! -f {answer} ]; do sleep 0.05; done; \
         for i in $(seq 1 30); do echo \"working $i\"; done; \
         while [ ! -f {finish} ]; do sleep 0.05; done; \
         mkdir -p .pdo/artifacts/w/iter-1/out; echo done > .pdo/artifacts/w/iter-1/out/output.md; \
         pdo complete; exec sleep 600",
        draws = dialog.draws,
        answer = answer.display(),
        finish = finish(answer).display(),
        shown = shown(answer).display()
    )
}

/// The agent of [`dialog_agent`], whose answer exits it at once, as Claude
/// Code exits on « No, exit ».
fn exiting_dialog_agent(dialog: &Dialog, answer: &Path) -> String {
    format!(
        "touch {shown}; {draws}; \
         while [ ! -f {answer} ]; do sleep 0.05; done; exit 1",
        draws = dialog.draws,
        answer = answer.display(),
        shown = shown(answer).display()
    )
}

/// Past the liveness sweep's 30 s: the embedded Runner's death is the sweep's.
const PAST_THE_SWEEP: Duration = Duration::from_secs(50);

async fn fails_once_the_answer_exits_the_harness(
    daemon: &TestDaemon,
    dialog: &Dialog,
    answer: &Path,
) {
    let run_id = create_run(daemon).await;
    until_shown(answer).await;
    wait_for(daemon, &run_id, "w awaiting", WITHIN_SECONDS, |r| {
        r["nodes"]["w"]["awaiting"]["cause"] == "harness_dialog"
    })
    .await;
    std::fs::write(answer, "2").unwrap();
    // The node's end and the Run's parking are two appends: wait for both, or a
    // read between them sees the Run still `running`.
    let run = wait_for(
        daemon,
        &run_id,
        "w failed and its Run settled",
        PAST_THE_SWEEP,
        |r| {
            (r["nodes"]["w"]["status"] == "failed" || r["nodes"]["w"]["status"] == "interrupted")
                && r["status"] != "running"
        },
    )
    .await;
    assert_eq!(run["nodes"]["w"]["status"], "failed", "{run:#}");
    let reason = run["nodes"]["w"]["failure_reason"]
        .as_str()
        .unwrap_or_default();
    assert!(
        reason.starts_with(&format!("harness_dialog_exit: {}", dialog.summary)),
        "{run:#}"
    );
    assert!(!reason.contains("logged in"), "{reason}");
    // A runtime give-up parks the Run on its user (ADR-0049), saying why.
    assert_eq!(run["status"], "awaiting_user", "{run:#}");
    assert_eq!(
        run["awaiting_reason_code"], "harness_dialog_exit",
        "{run:#}"
    );
    assert!(
        run["awaiting_reason"]
            .as_str()
            .unwrap_or_default()
            .starts_with("harness_dialog_exit: w: Claude Code asks"),
        "{run:#}"
    );
}

async fn awaits_on_the_dialog_then_resumes_once_answered(
    daemon: &TestDaemon,
    dialog: &Dialog,
    answer: &Path,
) {
    let run_id = create_run(daemon).await;
    until_shown(answer).await;
    let run = wait_for(daemon, &run_id, "w awaiting", WITHIN_SECONDS, |r| {
        r["nodes"]["w"]["status"] == "awaiting_user"
    })
    .await;
    assert_eq!(run["status"], "awaiting_user", "{run:#}");
    let awaiting = &run["nodes"]["w"]["awaiting"];
    assert_eq!(awaiting["cause"], "harness_dialog", "{run:#}");
    assert_eq!(awaiting["message"], dialog.text);
    assert_eq!(awaiting["dialog"]["id"], dialog.id);
    assert_eq!(awaiting["dialog"]["title"], "Claude Code is asking you");
    assert_eq!(run["awaiting_reason_code"], Value::Null, "not an incident");
    assert_eq!(
        run["awaiting_reason"],
        format!("w: {} · answer in the node's terminal", dialog.summary)
    );

    std::fs::write(answer, "1").unwrap();
    let run = wait_for(daemon, &run_id, "w resumed", WITHIN_SECONDS, |r| {
        r["nodes"]["w"]["status"] != "awaiting_user"
    })
    .await;
    assert_eq!(run["nodes"]["w"]["status"], "running", "{run:#}");
    assert_eq!(run["nodes"]["w"]["awaiting"], Value::Null, "{run:#}");
    std::fs::write(finish(answer), "").unwrap();
    let run = wait_for(
        daemon,
        &run_id,
        "the Run to complete",
        Duration::from_secs(60),
        |r| r["status"] == "completed" || r["status"] == "failed",
    )
    .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    let events = events(daemon, &run_id).await;
    let of = |kind: &str| {
        events
            .iter()
            .filter(|e| e["kind"] == kind && e["node_id"] == "w")
            .collect::<Vec<_>>()
    };
    assert_eq!(of("node_awaiting_user").len(), 1, "declared once");
    let resumed = of("node_resumed");
    assert_eq!(resumed.len(), 1, "{events:#?}");
    assert_eq!(resumed[0]["payload"]["source"], "harness_dialog_answered");
}

#[tokio::test]
async fn a_node_blocked_on_its_harness_dialog_awaits_you_then_resumes_on_the_embedded_runner() {
    let answers = tempfile::tempdir().unwrap();
    let answer = answers.path().join("answer");
    ensure_pdo_on_path();
    let daemon = TestDaemon::spawn_with_override(
        seed(AGENT_YAML, vec![("w", "do it".to_string())]),
        Some(dialog_agent(&MANAGED_SETTINGS, &answer)),
    )
    .await
    .unwrap();
    awaits_on_the_dialog_then_resumes_once_answered(&daemon, &MANAGED_SETTINGS, &answer).await;
}

#[tokio::test]
async fn a_node_blocked_on_its_harness_dialog_awaits_you_then_resumes_on_a_provided_runner() {
    let answers = tempfile::tempdir().unwrap();
    let answer = answers.path().join("answer");
    let f = agent_fixture(&dialog_agent(&MANAGED_SETTINGS, &answer)).await;
    awaits_on_the_dialog_then_resumes_once_answered(&f.daemon, &MANAGED_SETTINGS, &answer).await;
}

#[tokio::test]
async fn a_nested_daemon_also_awaits_on_the_harness_dialog_on_the_embedded_runner() {
    let answers = tempfile::tempdir().unwrap();
    let answer = answers.path().join("answer");
    ensure_pdo_on_path();
    let tail = dialog_agent(&MANAGED_SETTINGS, &answer);
    let daemon = TestDaemon::spawn_configured(
        seed(AGENT_YAML, vec![("w", "do it".to_string())]),
        |_, config| {
            config.tmux_cmd_override = Some(tail);
            config.nested_daemon = true;
        },
    )
    .await
    .unwrap();
    awaits_on_the_dialog_then_resumes_once_answered(&daemon, &MANAGED_SETTINGS, &answer).await;
}

#[tokio::test]
async fn a_nested_daemon_also_awaits_on_the_harness_dialog_on_a_provided_runner() {
    let answers = tempfile::tempdir().unwrap();
    let answer = answers.path().join("answer");
    let f = nested_agent_fixture(&dialog_agent(&MANAGED_SETTINGS, &answer)).await;
    awaits_on_the_dialog_then_resumes_once_answered(&f.daemon, &MANAGED_SETTINGS, &answer).await;
}

#[tokio::test]
async fn the_answer_exiting_the_harness_fails_the_node_on_the_embedded_runner() {
    let answers = tempfile::tempdir().unwrap();
    let answer = answers.path().join("answer");
    ensure_pdo_on_path();
    let daemon = TestDaemon::spawn_with_override(
        seed(AGENT_YAML, vec![("w", "do it".to_string())]),
        Some(exiting_dialog_agent(&MANAGED_SETTINGS, &answer)),
    )
    .await
    .unwrap();
    fails_once_the_answer_exits_the_harness(&daemon, &MANAGED_SETTINGS, &answer).await;
}

#[tokio::test]
async fn the_answer_exiting_the_harness_fails_the_node_on_a_provided_runner() {
    let answers = tempfile::tempdir().unwrap();
    let answer = answers.path().join("answer");
    let f = agent_fixture(&exiting_dialog_agent(&MANAGED_SETTINGS, &answer)).await;
    fails_once_the_answer_exits_the_harness(&f.daemon, &MANAGED_SETTINGS, &answer).await;
}

/// A daemon on the embedded Runner whose nodes run `agent`.
async fn embedded(agent: String) -> TestDaemon {
    ensure_pdo_on_path();
    TestDaemon::spawn_with_override(
        seed(AGENT_YAML, vec![("w", "do it".to_string())]),
        Some(agent),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn a_node_asked_to_trust_its_repository_awaits_you_then_resumes() {
    let answers = tempfile::tempdir().unwrap();
    let answer = answers.path().join("answer");
    let daemon = embedded(dialog_agent(&TRUST_REPOSITORY, &answer)).await;
    awaits_on_the_dialog_then_resumes_once_answered(&daemon, &TRUST_REPOSITORY, &answer).await;
}

#[tokio::test]
async fn refusing_to_trust_the_repository_fails_the_node_saying_what_was_asked() {
    let answers = tempfile::tempdir().unwrap();
    let answer = answers.path().join("answer");
    let daemon = embedded(exiting_dialog_agent(&TRUST_REPOSITORY, &answer)).await;
    fails_once_the_answer_exits_the_harness(&daemon, &TRUST_REPOSITORY, &answer).await;
}

#[tokio::test]
async fn a_node_on_the_older_trust_screen_awaits_you_then_resumes() {
    let answers = tempfile::tempdir().unwrap();
    let answer = answers.path().join("answer");
    let daemon = embedded(dialog_agent(&QUICK_SAFETY_CHECK, &answer)).await;
    awaits_on_the_dialog_then_resumes_once_answered(&daemon, &QUICK_SAFETY_CHECK, &answer).await;
}

/// A screen of Claude Code 2.1.358 asking for a permission (CORE-553).
macro_rules! permission_screen {
    ($name:literal) => {
        concat!(
            "cat '",
            env!("CARGO_MANIFEST_DIR"),
            "/../pdo-harness/tests/fixtures/dialogs/claude-2.1.358-permission-",
            $name,
            ".txt'"
        )
    };
}

/// The questions of an agent at work, one after the other.
const QUESTIONS: [&str; 2] = [
    permission_screen!("subagent-120-columns"),
    permission_screen!("subagent-34-columns"),
];

/// The file `name` of the `n`-th question of [`questions_agent`].
fn of_question(dir: &Path, name: &str, n: usize) -> PathBuf {
    dir.join(n.to_string()).join(name)
}

/// The shell command that takes a dialog off the screen.
const SCROLLS: &str = "for i in $(seq 1 30); do echo \"working $i\"; done";

/// The shell commands that end the node `w`.
const COMPLETES: &str = "mkdir -p .pdo/artifacts/w/iter-1/out; \
     echo done > .pdo/artifacts/w/iter-1/out/output.md; pdo complete; exec sleep 600";

/// An agent whose harness asks each of [`QUESTIONS`], the next one once told to
/// (`next`), then completes. Its files are in `dir`.
fn questions_agent(dir: &Path) -> String {
    let mut agent = String::new();
    for (n, draws) in QUESTIONS.iter().enumerate() {
        let answer = of_question(dir, "answer", n);
        std::fs::create_dir_all(answer.parent().unwrap()).unwrap();
        agent.push_str(&format!(
            "touch {shown}; {draws}; while [ ! -f {answer} ]; do sleep 0.05; done; {SCROLLS}; \
             while [ ! -f {next} ]; do sleep 0.05; done; ",
            shown = shown(&answer).display(),
            answer = answer.display(),
            next = of_question(dir, "next", n).display(),
        ));
    }
    agent + COMPLETES
}

async fn awaits_on_each_question_and_resumes_once_answered(daemon: &TestDaemon, dir: &Path) {
    let run_id = create_run(daemon).await;
    for n in 0..QUESTIONS.len() {
        let answer = of_question(dir, "answer", n);
        until_shown(&answer).await;
        let run = wait_for(daemon, &run_id, "w awaiting", WITHIN_SECONDS, |r| {
            r["nodes"]["w"]["status"] == "awaiting_user"
        })
        .await;
        assert_eq!(run["status"], "awaiting_user", "{run:#}");
        let awaiting = &run["nodes"]["w"]["awaiting"];
        assert_eq!(awaiting["cause"], "harness_dialog", "{run:#}");
        assert_eq!(awaiting["dialog"]["id"], "permission_request");
        assert_eq!(
            awaiting["message"],
            "Allow a command? Open the terminal, read the command, then answer « Yes » or « No »"
        );
        assert_eq!(
            run["awaiting_reason"],
            "w: Claude Code asks whether to run a command · answer in the node's terminal"
        );
        std::fs::write(&answer, "1").unwrap();
        wait_for(daemon, &run_id, "w resumed", WITHIN_SECONDS, |r| {
            r["nodes"]["w"]["status"] == "running"
        })
        .await;
        std::fs::write(of_question(dir, "next", n), "").unwrap();
    }
    assert_eq!(waits_of_the_completed(daemon, &run_id).await, (2, 2));
}

/// The waits `w` declared and those the watch lifted, its Run completed.
async fn waits_of_the_completed(daemon: &TestDaemon, run_id: &str) -> (usize, usize) {
    let run = wait_for(
        daemon,
        run_id,
        "the Run to complete",
        Duration::from_secs(60),
        |r| r["status"] == "completed" || r["status"] == "failed",
    )
    .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    let events = events(daemon, run_id).await;
    let declared = events.iter().filter(|e| e["kind"] == "node_awaiting_user");
    let lifted = events.iter().filter(|e| {
        e["kind"] == "node_resumed" && e["payload"]["source"] == "harness_dialog_answered"
    });
    (declared.count(), lifted.count())
}

#[tokio::test]
async fn each_question_of_an_agent_at_work_awaits_you_on_the_embedded_runner() {
    let dir = tempfile::tempdir().unwrap();
    let daemon = embedded(questions_agent(dir.path())).await;
    awaits_on_each_question_and_resumes_once_answered(&daemon, dir.path()).await;
}

#[tokio::test]
async fn each_question_of_an_agent_at_work_awaits_you_on_a_provided_runner() {
    let dir = tempfile::tempdir().unwrap();
    let f = agent_fixture(&questions_agent(dir.path())).await;
    awaits_on_each_question_and_resumes_once_answered(&f.daemon, dir.path()).await;
}

#[tokio::test]
async fn a_question_that_counts_down_to_its_own_refusal_never_awaits() {
    let draws = permission_screen!("countdown-120-columns");
    // On the screen for several readings of the watch.
    let daemon = embedded(format!("{draws}; sleep 9; {SCROLLS}; {COMPLETES}")).await;
    let run_id = create_run(&daemon).await;
    assert_eq!(waits_of_the_completed(&daemon, &run_id).await, (0, 0));
}

#[tokio::test]
async fn a_node_without_a_dialog_never_awaits() {
    let daemon = embedded(format!("echo 'working'; sleep 5; {COMPLETES}")).await;
    let run_id = create_run(&daemon).await;
    assert_eq!(waits_of_the_completed(&daemon, &run_id).await, (0, 0));
}
