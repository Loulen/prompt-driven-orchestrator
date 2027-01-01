//! The Relais de transcript of a Run set aside, from the Runner it left.

use super::fake::*;

use std::path::PathBuf;

use pdo_extension_api::RunnerId;

use crate::adapters::files::gzip;
use crate::application::Runner;
use crate::domain::contract::{AttemptKey, FromRunner, ToRunner, TranscriptDelta};

/// A Run set aside is on no Runner, and the one it left still offers the end
/// of its transcript, again and again: left out, unanswered, without a warning.
#[tokio::test(flavor = "multi_thread")]
async fn the_transcript_of_a_run_set_aside_is_left_out_without_a_warning() {
    let run = "20261130-000012-abc0012";
    let w = world();
    assigned(&w, run);
    let key = AttemptKey::new(run, "n", 1, 1);
    let (registry, asked) = (w.registry.clone(), key.clone());
    tokio::task::spawn_blocking(move || {
        let _ = registry.inventory(&[(asked, "s".into())]);
    })
    .await
    .unwrap();
    w.registry.set_aside_from(run, &RunnerId::new("r1"));
    w.registry.forget(run);

    let delta = FromRunner::TranscriptDelta(TranscriptDelta {
        key,
        harness: "claude".into(),
        working_dir: PathBuf::from(format!("/runner/{run}/.pdo/runs/{run}/worktree")),
        file: "sid.jsonl".into(),
        offset: 0,
        restart: false,
        gzip: gzip(b"closing\n"),
        last: false,
    });
    let ((), logged) = warned(|| w.end.send_from_runner(delta));
    assert!(logged.is_empty(), "{logged}");
    let answered = w
        .end
        .others
        .lock()
        .unwrap()
        .iter()
        .any(|m| matches!(m, ToRunner::TranscriptLength(_)));
    assert!(!answered);
}
