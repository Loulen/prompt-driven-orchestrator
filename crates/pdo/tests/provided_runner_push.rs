//! A node whose delivery the remote refuses on a Runner an extension provides
//! (CORE-405): its push failed, and its cause says so — the wording the web UI
//! titles « Push to origin failed » — with git's own cause after it. Git
//! errors name the host of a repository address and leave out its credentials.

use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pdo_runner::domain::push_failure::PUSH_FAILED;

use serde_json::{json, Value};

use crate::common::flow::git;
use crate::provided_runner::{create_run, events, fixture, run_state, script, wait_for, worktree};

/// A remote that takes a new branch and refuses every update of one.
const REFUSES_UPDATES: &str = "#!/usr/bin/env bash\n\
     while read -r old new ref; do\n\
       if [ \"$old\" != 0000000000000000000000000000000000000000 ]; then\n\
         echo \"updates refused by the test hook\" >&2\n\
         exit 1\n\
       fi\n\
     done\n";

#[tokio::test]
async fn a_push_the_remote_refuses_interrupts_the_node_naming_the_push_and_gits_cause() {
    let f = fixture([script("a"), script("b")], |_| {}).await;
    let hook = f.daemon.repo_root().join("remote.git/hooks/pre-receive");
    std::fs::write(&hook, REFUSES_UPDATES).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    let run_id = create_run(&f.daemon).await;
    let run = wait_for(
        &f.daemon,
        &run_id,
        "a interrupted",
        Duration::from_secs(60),
        |r| r["nodes"]["a"]["status"] == "interrupted",
    )
    .await;
    let reason = run["nodes"]["a"]["failure_reason"]
        .as_str()
        .unwrap_or_default();
    assert!(
        reason.starts_with("delivery_failed: ")
            && reason.contains(PUSH_FAILED)
            && reason.contains("updates refused by the test hook"),
        "the push named, git's cause kept: {run:#}"
    );
}

/// An Approve whose delivery the remote refuses leaves the Run where it was
/// (CORE-405 FP): its re-open (ADR-0049) is for a completion that lands. It
/// used to fire first, so the Run came back `running` with no node live.
#[tokio::test]
async fn an_approve_whose_push_the_remote_refuses_does_not_reopen_the_run() {
    // `a` writes its output, then fails: the Approve a user gives it delivers.
    let fails = format!("{}exit 1\n", script("a"));
    let f = fixture([fails, script("b")], |_| {}).await;
    let hook = f.daemon.repo_root().join("remote.git/hooks/pre-receive");
    std::fs::write(&hook, REFUSES_UPDATES).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let run_id = create_run(&f.daemon).await;
    // The Run parks on a's failure, awaiting the user's confirmation.
    let before = wait_for(
        &f.daemon,
        &run_id,
        "the Run parked on a's failure",
        Duration::from_secs(60),
        |r| r["nodes"]["a"]["status"] == "failed" && r["status"] == "awaiting_user",
    )
    .await;
    // The output the daemon validates, as a user who fixed it by hand leaves it.
    let out = worktree(&f.daemon, &run_id).join(".pdo/artifacts/a/iter-1/out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("output.md"), "fixed by hand\n").unwrap();

    let resp = reqwest::Client::new()
        .post(format!("{}/runs/{run_id}/commands", f.daemon.url()))
        .json(&json!({ "kind": "mark_node_done", "node_id": "a", "iter": 1 }))
        .send()
        .await
        .unwrap();
    let status = resp.status();
    let body: Value = resp.json().await.unwrap_or(Value::Null);
    assert!(
        body["error"] == "delivery_failed"
            && body["message"]
                .as_str()
                .is_some_and(|m| m.contains(PUSH_FAILED)),
        "the push is refused: {status}: {body}"
    );

    let run = run_state(&f.daemon, &run_id).await;
    let reopened = events(&f.daemon, &run_id)
        .await
        .iter()
        .any(|e| e["kind"] == "command_issued" && e["payload"]["command"] == "reopen_run");
    assert!(
        !reopened
            && run["status"] == "awaiting_user"
            && run["awaiting_reason_code"] == before["awaiting_reason_code"],
        "the refused Approve leaves the Run parked, not running: {run:#}"
    );
}

/// The daemon's log, whatever thread it is written from.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().write(bytes)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Log {
    /// The log of this process, which nextest gives one test.
    fn of_this_process() -> Self {
        let log = Self::default();
        let writer = log.clone();
        let _ = tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .try_init();
        log
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
    }
}

/// The Run's branch goes to the remote before its Runner clones it: nobody
/// answers at the address of `origin`, which holds a user and a token.
#[tokio::test]
async fn a_push_to_an_unreachable_server_names_its_host_and_leaves_out_its_credentials() {
    let log = Log::of_this_process();
    let f = fixture([script("a"), script("b")], |_| {}).await;
    let origin = "https://someone:t0ken-of-a-test@127.0.0.1:1/acme/app.git";
    git(
        f.daemon.repo_root(),
        &["remote", "set-url", "origin", origin],
    );

    let run_id = create_run(&f.daemon).await;
    let run = wait_for(
        &f.daemon,
        &run_id,
        "the preparation to end",
        Duration::from_secs(60),
        |r| r["status"] != "preparing",
    )
    .await;

    assert_eq!(run["status"], "failed", "{run:#}");
    let reason = run["failure_reason"].as_str().unwrap_or_default();
    assert!(
        reason.contains("127.0.0.1:1/acme/app.git"),
        "the error names the host and the path: {run:#}"
    );
    let events = events(&f.daemon, &run_id).await;
    assert!(!events.is_empty());
    let log = log.text();
    assert!(log.contains(&run_id), "the log is read: {log}");
    for (place, said) in [
        ("the Run", run.to_string()),
        ("its events", json!(events).to_string()),
        ("the log", log),
    ] {
        for held in ["t0ken-of-a-test", "someone"] {
            assert!(!said.contains(held), "{place} names `{held}`: {said}");
        }
    }
}
