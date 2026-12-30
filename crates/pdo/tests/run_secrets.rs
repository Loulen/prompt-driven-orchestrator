//! The Secrets confiés of a Run (CONTEXT.md), through the real binary against
//! a real daemon, dummy values only.
//!
//! - Given in a command line, a secret is used by a node through
//!   `pdo secret exec` and named by `pdo secret list`; another Run, a child
//!   Run included, has none of that name. No answer, no output and no event
//!   says the value, nor does the terminal it is typed in.
//! - It is erased when the Run ends, or at the next start of a daemon that
//!   stopped before; a Run reopened says so.
//! - Provided: it is on the Runner, by the extension when it makes the
//!   folders; it follows the Run to another Runner.
//! - The Transcript gardé shows the marker in its place.

use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use pdo::extension_api::RUN_SECRETS_DIR;
use pdo_harness::domain::secret_mask::MARKER;
use serde_json::{json, Value};

use crate::cli_operator::{pdo, Out};
use crate::common::flow::{
    complete_node, create_run, post_json, seed_solo, wait_node_status, wait_run_status,
    write_out_artifact,
};
use crate::common::{ensure_pdo_on_path, TestDaemon};
use crate::provided_runner::{
    agent_fixture_with, create_run as create_provided, events, run_state, runner_worktree,
    wait_node, Fixture,
};
use crate::provided_runner_resume_point::{
    asks_with_its_resume_point, holds_a_conversation, on_two_runners, post, RUNNER_B,
};

/// The dummy secret; shown nowhere but where a node asks for it.
pub(crate) const VALUE: &str = "blue-horse \"42\"";

/// The tail of a node: on `GO`, what the secret and the list say goes to
/// files of its worktree (the value itself in `seen`), then it waits.
const USES_IT: &str = "while [ ! -f GO ]; do sleep 0.05; done; \
     pdo secret exec DEMO -- sh -c 'printf %s \"$DEMO\"' > seen 2> refused; \
     echo $? > code; env | grep -c '^DEMO=' > outside; \
     pdo secret list > names; touch DONE; sleep 600";

/// `pdo secret set DEMO --run <run_id>`, `value` on its standard input.
pub(crate) async fn give(daemon: &TestDaemon, run_id: &str, value: &str) -> Out {
    let (url, cwd) = (daemon.url(), daemon.repo_root().to_path_buf());
    let (run_id, value) = (run_id.to_string(), value.to_string());
    let output = tokio::task::spawn_blocking(move || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_pdo"));
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("PDO_") {
                cmd.env_remove(key);
            }
        }
        let mut child = cmd
            .args(["secret", "set", "DEMO", "--run", &run_id])
            .current_dir(cwd)
            .env("PDO_DAEMON_URL", url)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        writeln!(stdin, "{value}").unwrap();
        drop(stdin);
        child.wait_with_output().unwrap()
    })
    .await
    .unwrap();
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let out = Out {
        code: output.status.code(),
        stdout: text(&output.stdout),
        stderr: text(&output.stderr),
    };
    assert!(!out.stdout.contains("horse") && !out.stderr.contains("horse"));
    out
}

pub(crate) async fn until(done: impl Fn() -> bool, what: &str) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !done() {
        assert!(Instant::now() < deadline, "never: {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn embedded() -> TestDaemon {
    embedded_with(USES_IT).await
}

/// A daemon whose nodes run `tail` in place of an agent.
pub(crate) async fn embedded_with(tail: &'static str) -> TestDaemon {
    ensure_pdo_on_path();
    TestDaemon::spawn_configured(
        |repo| seed_solo(repo, &[("solo", false)]),
        |root, config| {
            config.tmux_cmd_override = Some(tail.to_string());
            config.sandbox_home_override = Some(root.join("home"));
        },
    )
    .await
    .unwrap()
}

/// Where the embedded Runner keeps the secret of `run_id`.
fn file_of(daemon: &TestDaemon, run_id: &str) -> PathBuf {
    let private = daemon.repo_root().join("home/.pdo/private");
    private.join(run_id).join(RUN_SECRETS_DIR).join("DEMO")
}

/// What the node of `run_id` read once told to go.
async fn used(daemon: &TestDaemon, run_id: &str) -> impl Fn(&str) -> String {
    let worktree = daemon
        .repo_root()
        .join(".pdo/runs")
        .join(run_id)
        .join("worktree");
    std::fs::write(worktree.join("GO"), "").unwrap();
    until(|| worktree.join("DONE").exists(), "the node used it").await;
    move |file| std::fs::read_to_string(worktree.join(file)).unwrap()
}

/// A child of `parent`, created from its node's session.
async fn child_of(daemon: &TestDaemon, parent: &str) -> String {
    let answer = reqwest::Client::new()
        .post(format!("{}/runs", daemon.url()))
        .header("X-PDO-Session-Run-Id", parent)
        .header("X-PDO-Session-Node-Id", "worker")
        .json(&json!({ "pipeline": "solo", "input": "go", "target_repo": daemon.target_repo() }))
        .send()
        .await
        .unwrap();
    assert_eq!(answer.status(), 201);
    let body: Value = answer.json().await.unwrap();
    body["run_id"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn a_node_uses_the_secret_given_to_its_run_and_no_other_run_has_it() {
    let daemon = embedded().await;
    let run_id = create_run(&daemon, "solo").await;
    wait_node_status(&daemon, &run_id, "worker", "running").await;
    let child = child_of(&daemon, &run_id).await;
    let other = create_run(&daemon, "solo").await;
    for run in [&child, &other] {
        wait_node_status(&daemon, run, "worker", "running").await;
    }

    let given = give(&daemon, &run_id, VALUE).await;
    assert_eq!(
        given.ok(),
        format!("DEMO given to Run {run_id}, until it ends\n")
    );
    let file = file_of(&daemon, &run_id);
    assert_eq!(file.metadata().unwrap().mode() & 0o777, 0o600);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), VALUE);

    let read = used(&daemon, &run_id).await;
    assert_eq!(read("seen"), VALUE, "{}", read("refused"));
    assert_eq!(read("code"), "0\n");
    assert_eq!(read("outside"), "0\n", "for that command only");
    assert_eq!(read("names"), "DEMO\n");
    for run in [&child, &other] {
        let read = used(&daemon, run).await;
        assert_eq!((read("seen"), read("code")), ("".into(), "125\n".into()));
        let refused = read("refused");
        assert!(refused.contains("no secret of this name"), "{refused}");
        assert_eq!(read("names"), "");
    }

    let listed = daemon.get_json(&format!("/runs/{run_id}/secrets")).await;
    assert_eq!(listed["secrets"][0]["name"], "DEMO", "{listed}");
    assert!(listed["secrets"][0]["given_at"].is_string(), "{listed}");
    assert_eq!(listed["erased"], json!([]));
    let log = daemon.get_json(&format!("/runs/{run_id}/events")).await;
    let event = log
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["kind"] == "run_secret_given")
        .unwrap_or_else(|| panic!("no run_secret_given in {log}"));
    assert_eq!(event["payload"]["name"], "DEMO");
    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    for answer in [&listed, &log, &run] {
        assert!(!answer.to_string().contains("horse"), "{answer}");
    }
}

#[tokio::test]
async fn the_end_of_the_run_erases_its_secrets_and_a_reopened_run_says_so() {
    let daemon = embedded().await;
    let run_id = create_run(&daemon, "solo").await;
    wait_node_status(&daemon, &run_id, "worker", "running").await;
    give(&daemon, &run_id, VALUE).await.ok();
    let file = file_of(&daemon, &run_id);
    assert!(file.is_file());

    write_out_artifact(&daemon, &run_id, "worker");
    let (status, body) = complete_node(&daemon, &run_id, "worker").await;
    assert_eq!(status, 200, "{body}");
    wait_run_status(&daemon, &run_id, "completed").await;
    until(|| !file.exists(), "the secret erased").await;
    let folder = file.parent().unwrap().parent().unwrap();
    assert!(folder.is_dir(), "the Run may be reopened");

    let refused = give(&daemon, &run_id, VALUE).await;
    assert_eq!(refused.code, Some(1));
    assert!(refused.stderr.contains("has ended"), "{}", refused.stderr);
    assert!(!file.exists());
    let list = pdo(&daemon, &["secret", "list", "--run", &run_id]).await;
    assert_eq!(list.ok(), "");
    assert!(list.stderr.contains("Erased when the Run ended: DEMO"));

    // A daemon that stopped as the Run ended erases at its next start.
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, VALUE).unwrap();
    daemon.run_boot_recovery_tick().await;
    assert!(!file.exists());

    let (status, body) = post_json(
        &daemon,
        &format!("/runs/{run_id}/nodes/worker/retry"),
        json!({}),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    wait_node_status(&daemon, &run_id, "worker", "running").await;
    let read = used(&daemon, &run_id).await;
    let refused = read("refused");
    assert!(refused.contains("erased when this Run ended"), "{refused}");
    give(&daemon, &run_id, VALUE).await.ok();
    assert!(file.is_file(), "a Run reopened takes one again");
}

#[tokio::test]
async fn a_secret_that_cannot_be_one_is_refused_without_a_word_of_it() {
    let daemon = embedded().await;
    let run_id = create_run(&daemon, "solo").await;
    wait_node_status(&daemon, &run_id, "worker", "running").await;
    let put = |run: String, name: &'static str, body: &'static str| {
        let url = format!("{}/runs/{run}/secrets/{name}", daemon.url());
        async move {
            let answer = reqwest::Client::new().put(url).body(body).send().await;
            let answer = answer.unwrap();
            let status = answer.status().as_u16();
            let text = answer.text().await.unwrap();
            assert!(!text.contains("zebra"), "{text}");
            (status, text)
        }
    };
    for (name, body) in [
        ("DEMO", r#""zebra""#),
        ("DEMO", r#"{"value": ["zebra"]}"#),
        ("DEMO", r#"{"value": "zebra"#),
        ("DEMO", r#"{"value": "abc"}"#),
        ("DEMO", r#"{"value": ""}"#),
        ("PDO_TOKEN", r#"{"value": "zebra"}"#),
        ("..%2Fzone", r#"{"value": "zebra"}"#),
    ] {
        let (status, text) = put(run_id.clone(), name, body).await;
        assert_eq!(status, 400, "{name} {text}");
    }
    let (status, text) = put("no-such-run".into(), "DEMO", r#"{"value": "zebra"}"#).await;
    assert_eq!(status, 404, "{text}");
    let unknown = pdo(&daemon, &["secret", "list", "--run", "no-such-run"]).await;
    assert_eq!(unknown.code, Some(4), "{}", unknown.stderr);
    let secrets = daemon.get_json(&format!("/runs/{run_id}/secrets")).await;
    assert_eq!(secrets["secrets"], json!([]), "{secrets}");
}

/// `pdo secret set DEMO --run <run_id>` in a terminal of its own, at its prompt.
struct AtThePrompt {
    terminal: portable_pty::PtyPair,
    /// The terminal's modes before the command, as text.
    modes: String,
    command: Box<dyn portable_pty::Child + Send + Sync>,
    screen: Box<dyn std::io::Read + Send>,
    shown: Vec<u8>,
}

fn modes(terminal: &portable_pty::PtyPair) -> String {
    format!("{:?}", terminal.master.get_termios().unwrap())
}

fn at_the_prompt(url: &str, run_id: &str) -> AtThePrompt {
    let size = portable_pty::PtySize::default();
    let terminal = portable_pty::native_pty_system().openpty(size).unwrap();
    let modes = modes(&terminal);
    let mut cmd = portable_pty::CommandBuilder::new(env!("CARGO_BIN_EXE_pdo"));
    cmd.args(["secret", "set", "DEMO", "--run", run_id]);
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("PDO_") {
            cmd.env_remove(key);
        }
    }
    cmd.env("PDO_DAEMON_URL", url);
    let command = terminal.slave.spawn_command(cmd).unwrap();
    let mut screen = terminal.master.try_clone_reader().unwrap();
    let (mut shown, mut byte) = (Vec::new(), [0]);
    while !shown.ends_with(b"(not shown): ") {
        assert_eq!(screen.read(&mut byte).unwrap(), 1);
        shown.push(byte[0]);
    }
    AtThePrompt {
        terminal,
        modes,
        command,
        screen,
        shown,
    }
}

/// The value typed at the prompt; what the terminal showed, once the command
/// ended.
fn typed_in_a_terminal(url: String, run_id: &str) -> String {
    let mut at = at_the_prompt(&url, run_id);
    let mut keys = at.terminal.master.take_writer().unwrap();
    // At the prompt the echo is off already. Ctrl-Z does nothing there.
    keys.write_all(format!("\x1a{VALUE}\n").as_bytes()).unwrap();
    drop(at.terminal.slave);
    // The end of a terminal is an error on Linux.
    let _ = at.screen.read_to_end(&mut at.shown);
    let shown = String::from_utf8_lossy(&at.shown).into_owned();
    assert!(at.command.wait().unwrap().success(), "{shown}");
    shown
}

#[test]
fn a_prompt_interrupted_gives_the_terminal_back_as_it_was() {
    type Interrupt = fn(&AtThePrompt);
    let ctrl_c: Interrupt = |at| {
        let mut keys = at.terminal.master.take_writer().unwrap();
        keys.write_all(b"blue-ho\x03").unwrap();
    };
    let killed: Interrupt = |at| {
        let pid = at.command.process_id().unwrap() as i32;
        // SAFETY: a signal to the child this test holds, not waited for yet.
        assert_eq!(unsafe { libc::kill(pid, libc::SIGTERM) }, 0);
    };
    for interrupt in [ctrl_c, killed] {
        let mut at = at_the_prompt("http://127.0.0.1:9", "r1");
        assert_ne!(modes(&at.terminal), at.modes, "the echo is off");
        interrupt(&at);
        assert!(!at.command.wait().unwrap().success());
        assert_eq!(modes(&at.terminal), at.modes);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_secret_typed_in_a_terminal_is_never_shown() {
    let daemon = embedded().await;
    let run_id = create_run(&daemon, "solo").await;
    wait_node_status(&daemon, &run_id, "worker", "running").await;
    let (url, run) = (daemon.url(), run_id.clone());
    let shown = tokio::task::spawn_blocking(move || typed_in_a_terminal(url, &run))
        .await
        .unwrap();
    assert!(!shown.contains("horse"), "{shown}");
    assert!(shown.contains("DEMO given to Run"), "{shown}");
    let kept = std::fs::read_to_string(file_of(&daemon, &run_id)).unwrap();
    assert_eq!(kept, VALUE);
}

/// Every file named `DEMO` under `dir`, in a folder of secrets.
fn secrets_under(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.ends_with(Path::new(RUN_SECRETS_DIR).join("DEMO")) {
            found.push(path);
        } else if entry.file_type().is_ok_and(|t| t.is_dir()) {
            found.extend(secrets_under(&path));
        }
    }
    found
}

async fn archive(f: &Fixture, run_id: &str) {
    let body = json!({ "kind": "cleanup_run", "force": true });
    post(&f.daemon, &format!("/runs/{run_id}/commands"), body).await;
    f.daemon.teardowns_settled().await;
}

/// Every transcript under `dir`, as text.
fn all_text(dir: &Path) -> String {
    let mut out = String::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.push_str(&all_text(&path));
        } else {
            out.push_str(&std::fs::read_to_string(&path).unwrap_or_default());
        }
    }
    out
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_provided_runner_keeps_the_secret_until_the_end_and_the_archive_masks_it() {
    let f = agent_fixture_with(|setup| {
        setup.tmux_cmd = Some(USES_IT.to_string());
    })
    .await;
    let run_id = create_provided(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    give(&f.daemon, &run_id, VALUE).await.ok();
    let on_runner = f.daemon.repo_root().join("runner-root");
    assert_eq!(secrets_under(&on_runner).len(), 1);

    // The node prints it: its transcript, live, shows it raw.
    let clone = runner_worktree(&f.daemon, &run_id).await;
    std::fs::write(clone.join("GO"), "").unwrap();
    until(|| clone.join("DONE").exists(), "the node used it").await;
    let seen = std::fs::read_to_string(clone.join("seen")).unwrap();
    assert_eq!(seen, VALUE);
    holds_a_conversation(&f, &run_id, &clone).await;
    let sid = f.daemon.pinned_session_id(&run_id, "w").await;
    let said = json!({
        "type": "user",
        "message": { "role": "user", "content": format!("got {seen}.") },
    });
    let transcript = crate::provided_runner_resume_point::project_dir(&f, &clone);
    let mut lines = std::fs::OpenOptions::new()
        .append(true)
        .open(transcript.join(format!("{sid}.jsonl")))
        .unwrap();
    writeln!(lines, "{said}").unwrap();
    let mirror = f.daemon.repo_root().join(".pdo/runs").join(&run_id);
    let mirror = mirror.join("transcripts");
    until(|| all_text(&mirror).contains("horse"), "the mirror has it").await;

    let cancel = json!({ "kind": "cancel_run" });
    post(&f.daemon, &format!("/runs/{run_id}/commands"), cancel).await;
    let root = f.daemon.repo_root().to_path_buf();
    until(|| secrets_under(&root).is_empty(), "erased on both sides").await;

    archive(&f, &run_id).await;
    let run = run_state(&f.daemon, &run_id).await;
    assert!(run.get("archive_incomplete").is_none(), "{run:#}");
    let durable = f.daemon.durable_run_dir(&run_id);
    let kept = all_text(&durable.join("transcripts"));
    assert!(kept.contains(&format!("got {MARKER}.")), "{kept}");
    assert!(kept.contains("AUBERGINE") && !kept.contains("horse"));
    assert!(
        !all_text(&durable).contains("digest"),
        "nothing finds it now"
    );
    let log = events(&f.daemon, &run_id).await;
    assert!(!format!("{log:?}").contains("horse"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_secret_follows_its_run_to_another_runner() {
    let f = agent_fixture_with(|setup| {
        on_two_runners(setup);
        setup.resume_to = Some(RUNNER_B.to_string());
    })
    .await;
    let run_id = create_provided(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    give(&f.daemon, &run_id, VALUE).await.ok();
    holds_a_conversation(&f, &run_id, &clone).await;
    asks_with_its_resume_point(&f, &run_id, &clone).await;
    let path = format!("/runs/{run_id}/set-aside");
    post(&f.daemon, &path, json!({})).await;

    let resume = json!({ "kind": "resume_run" });
    post(&f.daemon, &format!("/runs/{run_id}/commands"), resume).await;
    crate::provided_runner_resume_point::completes(&f, &run_id).await;

    // It completed there; its secret had come before its session, and went.
    let run = run_state(&f.daemon, &run_id).await;
    assert_eq!(run["runner"], RUNNER_B, "{run:#}");
    assert_eq!(run["secrets"]["erased"], json!(["DEMO"]), "{run:#}");
    let root = f.daemon.repo_root().to_path_buf();
    until(|| secrets_under(&root).is_empty(), "erased everywhere").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_extension_that_makes_the_folders_keeps_and_erases_the_secrets() {
    let base = tempfile::tempdir().unwrap();
    let arg = format!("--private-dirs={}", base.path().display());
    let f = agent_fixture_with(|setup| {
        setup.tmux_cmd = Some(USES_IT.to_string());
        setup.args = vec![arg];
    })
    .await;
    let run_id = create_provided(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let calls = || std::fs::read_to_string(base.path().join("calls")).unwrap();

    give(&f.daemon, &run_id, VALUE).await.ok();
    assert!(calls().contains(&format!("put {run_id}/DEMO\n")));
    let list = pdo(&f.daemon, &["secret", "list", "--run", &run_id]).await;
    assert_eq!(list.ok(), "DEMO\n");
    let clone = runner_worktree(&f.daemon, &run_id).await;
    std::fs::write(clone.join("GO"), "").unwrap();
    until(|| clone.join("DONE").exists(), "the node used it").await;
    let seen = std::fs::read_to_string(clone.join("seen")).unwrap();
    assert_eq!(seen, VALUE);

    let cancel = json!({ "kind": "cancel_run" });
    post(&f.daemon, &format!("/runs/{run_id}/commands"), cancel).await;
    until(|| calls().contains(&format!("erase {run_id}\n")), "erased").await;
    until(|| secrets_under(base.path()).is_empty(), "gone").await;
    assert!(base.path().join(&run_id).is_dir(), "its folder stays");
}
