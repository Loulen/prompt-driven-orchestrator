//! The sessions of a Run on a Runner an extension provides (CORE-388): the
//! agent's API relayed with its exit codes, a completion asked during a cut
//! of the link applied once after it, the terminal typed into through the
//! PTY bridge, the transcript mirrored and counted.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;

use crate::provided_runner::{
    agent_fixture, create_run, events, fixture, run_state, runner_worktree, script, wait_for,
    wait_node, worktree,
};
use crate::test_extension::runners::RUNNER;

/// The tail of an agent session on the Runner: says it is up, waits for `GO`,
/// completes, keeps its session.
const WAIT_THEN_COMPLETE: &str = "echo up > agent.up; while [ ! -f GO ]; do sleep 0.2; done; \
     pdo complete; echo $? > complete.code; sleep 600";

fn output_of(daemon: &crate::common::TestDaemon, run_id: &str, node: &str) -> String {
    std::fs::read_to_string(
        worktree(daemon, run_id)
            .join(".pdo/artifacts")
            .join(node)
            .join("iter-1/out/output.md"),
    )
    .unwrap_or_default()
}

#[tokio::test]
async fn the_agents_calls_reach_the_daemon_through_the_runner_with_their_exit_codes() {
    let a = "#!/usr/bin/env bash\nset -u\n\
             pdo ext test exit 4; echo \"refused=$?\" >> codes\n\
             pdo ext test echo hi there > ext.out; echo \"ext=$?\" >> codes\n\
             pdo wait-user --message 'a question' 2>> codes; echo \"wait=$?\" >> codes\n\
             cat codes ext.out > \"$PDO_OUTPUT_OUT\"\n"
        .to_string();
    let f = fixture([a, script("b")], |_| {}).await;
    let run_id = create_run(&f.daemon).await;
    let run = wait_for(
        &f.daemon,
        &run_id,
        "the Run to end",
        Duration::from_secs(90),
        |r| r["status"] == "completed" || r["status"] == "failed",
    )
    .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    let output = output_of(&f.daemon, &run_id, "a");
    assert!(
        output.contains("refused=4"),
        "the extension's exit code: {output}"
    );
    assert!(
        output.contains("ext=0") && output.contains("hi there"),
        "{output}"
    );
    // A script node waits on nobody: the daemon refuses, still its turn (3),
    // and its sentence reaches the agent through the Runner.
    assert!(
        output.contains("wait=3") && output.contains("node_is_script"),
        "{output}"
    );
    // The extension's command ran for the node, through the Runner.
    let calls = f.control.cli_calls();
    assert!(
        calls.iter().any(|c| c.args == ["echo", "hi", "there"]),
        "{calls:?}"
    );
}

// Several threads: during the cut, the daemon waits for replies that never come, each on
// the thread that asked. On the test's single thread that froze the daemon for 80 to 130 s.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_completion_asked_while_the_link_is_cut_is_applied_once_after() {
    let f = agent_fixture(WAIT_THEN_COMPLETE).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    let out = clone.join(".pdo/artifacts/w/iter-1/out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("output.md"), "written on the Runner\n").unwrap();

    // The node is `running` before its session exists: cut earlier, the link would lose the
    // order to create it, and no agent would ask anything.
    crate::provided_runner_tentative::wait_file(&clone.join("agent.up")).await;
    f.control.runners.cut(RUNNER, true);
    std::fs::write(clone.join("GO"), "").unwrap();
    // The agent is told « accepted, applied when the link is back ».
    // Read once written: the file exists, empty, before `echo` writes it.
    let code = crate::provided_runner_tentative::wait_file(&clone.join("complete.code")).await;
    assert_eq!(code, "0");
    assert_eq!(
        run_state(&f.daemon, &run_id).await["nodes"]["w"]["status"],
        "running"
    );

    f.control.runners.cut(RUNNER, false);
    let run = wait_for(
        &f.daemon,
        &run_id,
        "the Run to complete",
        Duration::from_secs(60),
        |r| r["status"] == "completed",
    )
    .await;
    assert_eq!(run["nodes"]["w"]["status"], "completed");
    tokio::time::sleep(Duration::from_secs(2)).await;
    let completed = events(&f.daemon, &run_id)
        .await
        .into_iter()
        .filter(|e| e["kind"] == "node_completed" && e["node_id"] == "w")
        .count();
    assert_eq!(completed, 1, "applied once");
    assert_eq!(
        output_of(&f.daemon, &run_id, "w"),
        "written on the Runner\n"
    );
}

#[tokio::test]
async fn the_terminal_of_a_node_on_the_runner_is_typed_into_through_the_bridge() {
    let f = agent_fixture(
        "read -r line; mkdir -p .pdo/artifacts/w/iter-1/out; \
         printf '%s\\n' \"$line\" > .pdo/artifacts/w/iter-1/out/output.md; \
         pdo complete; sleep 600",
    )
    .await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let session = format!("pdo-{run_id}-w-iter-1");
    let (mut ws, _) =
        tokio_tungstenite::connect_async(format!("ws://{}/sessions/{session}/pty", f.daemon.addr))
            .await
            .expect("the terminal opens");
    // Let the attach on the Runner settle, then type.
    tokio::time::sleep(Duration::from_millis(500)).await;
    ws.send(Message::Binary(b"typed from the browser\r".to_vec().into()))
        .await
        .unwrap();
    let mut seen = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while !String::from_utf8_lossy(&seen).contains("typed from the browser") {
        match tokio::time::timeout_at(deadline, ws.next()).await {
            Ok(Some(Ok(Message::Binary(bytes)))) => seen.extend_from_slice(&bytes),
            Ok(Some(Ok(_))) => {}
            other => panic!("no echo of the keystrokes: {other:?}; seen {seen:?}"),
        }
    }
    wait_node(&f.daemon, &run_id, "w", "completed").await;
    assert_eq!(
        output_of(&f.daemon, &run_id, "w"),
        "typed from the browser\n"
    );
    let _ = ws.close(None).await;
}

/// CORE-693: scrolled up on the Runner's tmux, the terminal goes back to its
/// end and the agent reads the whole message.
#[tokio::test]
async fn text_typed_after_a_scroll_reaches_the_node_on_the_runner_whole() {
    let f = agent_fixture(
        "seq 1 220; IFS= read -r line; mkdir -p .pdo/artifacts/w/iter-1/out; \
         printf '%s\\n' \"$line\" > .pdo/artifacts/w/iter-1/out/output.md; \
         pdo complete; sleep 600",
    )
    .await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let session = format!("pdo-{run_id}-w-iter-1");
    let (mut ws, _) =
        tokio_tungstenite::connect_async(format!("ws://{}/sessions/{session}/pty", f.daemon.addr))
            .await
            .expect("the terminal opens");
    see(&mut ws, "220").await;
    // Two notches of the wheel: the first enters copy mode, the second scrolls.
    for _ in 0..2 {
        ws.send(Message::Binary(b"\x1b[<64;10;10M".to_vec().into()))
            .await
            .unwrap();
    }
    // tmux's position marker, `[5/197]`: the pane is scrolled up.
    see(&mut ws, "[5/").await;
    for key in "Go on, please\r".bytes() {
        ws.send(Message::Binary(vec![key].into())).await.unwrap();
    }
    wait_node(&f.daemon, &run_id, "w", "completed").await;
    assert_eq!(output_of(&f.daemon, &run_id, "w"), "Go on, please\n");
    let _ = ws.close(None).await;
}

/// CORE-693: the Interrupt button's request crosses to the Runner, which
/// presses Escape in its own tmux, scrolled up or not.
#[tokio::test]
async fn an_interrupt_reaches_the_node_on_the_runner() {
    let f = agent_fixture(
        "seq 1 220; IFS= read -r line; mkdir -p .pdo/artifacts/w/iter-1/out; \
         printf '%s\\n' \"$line\" > .pdo/artifacts/w/iter-1/out/output.md; \
         pdo complete; sleep 600",
    )
    .await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let session = format!("pdo-{run_id}-w-iter-1");
    let (mut ws, _) =
        tokio_tungstenite::connect_async(format!("ws://{}/sessions/{session}/pty", f.daemon.addr))
            .await
            .expect("the terminal opens");
    see(&mut ws, "220").await;
    for _ in 0..2 {
        ws.send(Message::Binary(b"\x1b[<64;10;10M".to_vec().into()))
            .await
            .unwrap();
    }
    see(&mut ws, "[5/").await;
    ws.send(Message::Text(r#"{"type":"interrupt"}"#.into()))
        .await
        .unwrap();
    let answer = tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            match ws.next().await {
                Some(Ok(Message::Text(text))) if text.contains("interrupted") => return text,
                Some(Ok(_)) => {}
                other => panic!("the interrupt got no answer: {other:?}"),
            }
        }
    })
    .await
    .expect("an answer");
    assert_eq!(answer.as_str(), r#"{"sent":true,"type":"interrupted"}"#);
    ws.send(Message::Binary(b"\r".to_vec().into()))
        .await
        .unwrap();
    wait_node(&f.daemon, &run_id, "w", "completed").await;
    assert_eq!(output_of(&f.daemon, &run_id, "w"), "\u{1b}\n");
    let _ = ws.close(None).await;
}

/// Read the terminal until it shows `needle`.
async fn see<S>(ws: &mut S, needle: &str)
where
    S: futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    let mut seen = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while !String::from_utf8_lossy(&seen).contains(needle) {
        match tokio::time::timeout_at(deadline, ws.next()).await {
            Ok(Some(Ok(Message::Binary(bytes)))) => seen.extend_from_slice(&bytes),
            Ok(Some(Ok(_))) => {}
            other => panic!(
                "never saw {needle:?}: {other:?}; seen {:?}",
                String::from_utf8_lossy(&seen)
            ),
        }
    }
}

#[tokio::test]
async fn the_transcript_of_a_node_on_the_runner_is_mirrored_and_its_tokens_counted() {
    let f = agent_fixture(WAIT_THEN_COMPLETE).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    let sid = f.daemon.pinned_session_id(&run_id, "w").await;
    let home = f.daemon.repo_root().join("runner-home");
    let project = home
        .join(".claude/projects")
        .join(pdo_harness::claude_transcript::encode_working_dir(&clone));
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(
        project.join(format!("{sid}.jsonl")),
        "{\"type\":\"assistant\",\"requestId\":\"r1\",\"message\":{\"id\":\"m1\",\
         \"model\":\"claude-opus-4-8\",\"usage\":{\"input_tokens\":1000000,\"output_tokens\":0}}}\n",
    )
    .unwrap();
    let out = clone.join(".pdo/artifacts/w/iter-1/out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("output.md"), "done\n").unwrap();
    std::fs::write(clone.join("GO"), "").unwrap();

    wait_node(&f.daemon, &run_id, "w", "completed").await;
    let mirrored = f
        .daemon
        .repo_root()
        .join(".pdo/runs")
        .join(&run_id)
        .join("transcripts")
        .join(pdo_harness::claude_transcript::encode_working_dir(
            &worktree(&f.daemon, &run_id),
        ))
        .join(format!("{sid}.jsonl"));
    assert!(mirrored.is_file(), "{}", mirrored.display());
    let run = wait_for(
        &f.daemon,
        &run_id,
        "the Run's cost",
        Duration::from_secs(20),
        |r| r["cost"]["usd"].as_f64().is_some_and(|usd| usd > 0.0),
    )
    .await;
    assert!(
        (run["cost"]["usd"].as_f64().unwrap() - 5.0).abs() < 1e-9,
        "{run:#}"
    );
    let _ = json!(null);
    let _: Option<Value> = None;
}
