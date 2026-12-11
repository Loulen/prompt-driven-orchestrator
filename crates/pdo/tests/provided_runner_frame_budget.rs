//! A node on a provided Runner whose iteration outgrows one frame of the
//! link (CORE-545): its `pdo complete` and its Fin de nœud, each one message,
//! ship what fits in their budget and leave a note for the rest, so the link,
//! which breaks on a frame over 16 MiB as a WebSocket transport's does, holds
//! for every Run of the Runner.
//!
//! Each session waits for its go (`go-<run>`), writes its output (and, for a
//! Run marked `heavy-<run>`, 27 MB of videos moved into `live/` at once, six
//! of 4.5 MB: two fit in one message, and the live relay, one per beat,
//! brings few before the completion), then completes out of the session
//! (`setsid`), saying how in `<run>.complete`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

use crate::provided_runner::{
    agent_fixture, create_run, events, runner_worktree, wait_for, wait_node, worktree, Fixture,
};
use crate::provided_runner_resume_point::{project_dir, until};
use crate::provided_runner_tentative::wait_file;
use crate::test_extension::runners::RUNNER;

const TAIL: &str = "H=\"$HOME/frames\"; mkdir -p \"$H\"; \
     while [ ! -f \"$H/go-$PDO_RUN_ID\" ]; do sleep 0.2; done; \
     d=.pdo/artifacts/w/iter-$PDO_NODE_ITER; mkdir -p \"$d/out\" \"$d/live/review\"; \
     echo \"done in $PDO_RUN_ID\" > \"$d/out/output.md\"; \
     if [ -f \"$H/heavy-$PDO_RUN_ID\" ]; then c=\"$H/clips-$PDO_RUN_ID\"; mkdir -p \"$c\"; \
       for i in 1 2 3 4 5 6; do head -c 4500000 /dev/urandom > \"$c/clip-$i.mp4\"; done; \
       rmdir \"$d/live/review\"; mv \"$c\" \"$d/live/review\"; fi; \
     setsid sh -c 'pdo complete > \"$0.log\" 2>&1; echo \"complete=$?\" > \"$0\"' \"$H/$PDO_RUN_ID.complete\"; \
     sleep 600";

fn frames(f: &Fixture) -> PathBuf {
    f.daemon.repo_root().join("runner-home/frames")
}

/// Let `run_id`'s session go: its `pdo complete` is accepted.
async fn completes(f: &Fixture, run_id: &str) {
    std::fs::write(frames(f).join(format!("go-{run_id}")), "").unwrap();
    let said = wait_file(&frames(f).join(format!("{run_id}.complete"))).await;
    let log = std::fs::read_to_string(frames(f).join(format!("{run_id}.complete.log")))
        .unwrap_or_default();
    assert_eq!(said, "complete=0", "pdo complete: {log}");
}

async fn run_ends(f: &Fixture, run_id: &str) -> Value {
    wait_for(
        &f.daemon,
        run_id,
        "the Run to end",
        Duration::from_secs(120),
        |r| {
            r["status"] == "completed"
                || r["status"] == "failed"
                || r["nodes"]["w"]["status"] == "interrupted"
        },
    )
    .await
}

/// A main transcript of `w` on the Runner, 8 MB that gzip halves at best,
/// and a subagent's: the Fin de nœud ships them with the outputs.
async fn a_long_conversation(f: &Fixture, run_id: &str, clone: &Path) -> String {
    let sid = f.daemon.pinned_session_id(run_id, "w").await;
    let project = project_dir(f, clone);
    std::fs::create_dir_all(project.join(&sid).join("subagents")).unwrap();
    // 4 MB of noise as hex, off the runtime the daemon under test runs on.
    let noise: String = tokio::task::spawn_blocking(|| {
        use std::io::Read;
        let mut bytes = vec![0u8; 4_000_000];
        std::fs::File::open("/dev/urandom")
            .unwrap()
            .read_exact(&mut bytes)
            .unwrap();
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut hex = String::with_capacity(bytes.len() * 2);
        for b in bytes {
            hex.push(HEX[usize::from(b >> 4)] as char);
            hex.push(HEX[usize::from(b & 0xf)] as char);
        }
        hex
    })
    .await
    .unwrap();
    let line = format!(
        "{{\"type\":\"user\",\"message\":{{\"role\":\"user\",\"content\":\"{noise}\"}}}}\n"
    );
    std::fs::write(project.join(format!("{sid}.jsonl")), line).unwrap();
    std::fs::write(project.join(&sid).join("subagents/agent-1.jsonl"), "{}\n").unwrap();
    sid
}

#[tokio::test]
async fn a_completion_past_a_frame_completes_its_node_and_the_link_holds_for_every_run() {
    let f = agent_fixture(TAIL).await;
    // Another Run of the same Runner, at work while the heavy one completes.
    let other = create_run(&f.daemon).await;
    wait_node(&f.daemon, &other, "w", "running").await;
    let heavy = create_run(&f.daemon).await;
    wait_node(&f.daemon, &heavy, "w", "running").await;
    let clone = runner_worktree(&f.daemon, &heavy).await;
    let sid = a_long_conversation(&f, &heavy, &clone).await;
    let links = f.control.runners.links_asked(RUNNER);

    std::fs::write(frames(&f).join(format!("heavy-{heavy}")), "").unwrap();
    completes(&f, &heavy).await;
    let run = run_ends(&f, &heavy).await;
    assert_eq!(run["status"], "completed", "{run:#}");

    // What did not fit stayed on the Runner, a note in its place.
    let iteration = worktree(&f.daemon, &heavy).join(".pdo/artifacts/w/iter-1");
    let output = std::fs::read_to_string(iteration.join("out/output.md")).unwrap();
    assert!(output.contains(&heavy), "{output}");
    // Each clip is on the daemon or noted, never both: the completion shipped
    // two, the Fin de nœud, with its transcript, room for one only, the live
    // relay maybe one or two more.
    let review = iteration.join("live/review");
    let mut notes = Vec::new();
    for i in 1..=6 {
        let clip = review.join(format!("clip-{i}.mp4"));
        let note = std::fs::read_to_string(review.join(format!("clip-{i}.mp4.not-shipped.md")));
        assert!(
            clip.is_file() != note.is_ok(),
            "clip-{i}: held {}, noted {}",
            clip.is_file(),
            note.is_ok()
        );
        notes.extend(note.ok());
        assert!(
            clone
                .join(format!(".pdo/artifacts/w/iter-1/live/review/clip-{i}.mp4"))
                .is_file(),
            "clip-{i} still on the Runner"
        );
    }
    assert!(!notes.is_empty(), "no clip stayed on the Runner");
    assert!(
        notes.iter().all(|n| n.contains("4500000 bytes")),
        "{notes:#?}"
    );
    // The Fin de nœud shipped the transcript with the outputs.
    let mirrored = f
        .daemon
        .repo_root()
        .join(".pdo/runs")
        .join(&heavy)
        .join("transcripts")
        .join(pdo_harness::claude_transcript::encode_working_dir(
            &worktree(&f.daemon, &heavy),
        ))
        .join(format!("{sid}.jsonl"));
    until(
        "the transcript in the mirror",
        Duration::from_secs(20),
        || std::fs::metadata(&mirrored).is_ok_and(|m| m.len() > 8_000_000),
    )
    .await;

    // The link held: never opened again, and the other Run still completes.
    assert_eq!(
        f.control.runners.links_asked(RUNNER),
        links,
        "the link broke"
    );
    completes(&f, &other).await;
    let run = run_ends(&f, &other).await;
    assert_eq!(run["status"], "completed", "{run:#}");
    assert_eq!(
        f.control.runners.links_asked(RUNNER),
        links,
        "the link broke"
    );
    for run_id in [&heavy, &other] {
        let text = serde_json::to_string(&events(&f.daemon, run_id).await).unwrap();
        assert!(!text.contains("runner_lost"), "{text}");
    }
}
