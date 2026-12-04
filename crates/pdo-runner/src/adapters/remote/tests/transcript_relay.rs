//! The Relais de transcript on the daemon's end of a provided Runner.

use super::fake::*;

use std::path::PathBuf;

use crate::application::Runner;
use crate::domain::contract::{AttemptKey, FromRunner, RunnerRequest, ToRunner};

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
