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

/// At a new link, the daemon says the length of every file it mirrors for a
/// live Tentative, as a refusal: the Runner resumes from there at its next
/// beat. A Tentative whose Fin de nœud came is no longer said.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_link_tells_the_runner_the_length_the_mirror_holds() {
    use crate::adapters::files::gzip;
    use crate::domain::contract::{TranscriptDelta, TranscriptLength};

    let run = "20261130-000010-abc0010";
    let w = world();
    *w.end.revision.lock().unwrap() = crate::domain::contract::PROTOCOL_REVISION;
    assigned(&w, run);
    let open = |w: &World| {
        let registry = w.registry.clone();
        async move {
            tokio::task::spawn_blocking(move || {
                let _ = registry.inventory(&[(AttemptKey::new(run, "n", 1, 1), "s".into())]);
            })
            .await
            .unwrap();
        }
    };
    open(&w).await;
    let key = AttemptKey::new(run, "n", 1, 1);
    for (harness, file, text) in [
        ("claude", "sid.jsonl", "a\nb\n"),
        ("pi", "2026-12-04T10-00-00-000Z_sid.jsonl", "p\n"),
    ] {
        w.end
            .send_from_runner(FromRunner::TranscriptDelta(TranscriptDelta {
                key: key.clone(),
                harness: harness.into(),
                working_dir: PathBuf::from(format!("/runner/{run}/.pdo/runs/{run}/worktree")),
                file: file.into(),
                offset: 0,
                restart: false,
                gzip: gzip(text.as_bytes()),
            }));
    }
    // The pi session is mirrored in pi's own folder of the mirror.
    let pi = w
        .repo
        .path()
        .join(".pdo/runs")
        .join(run)
        .join("transcripts/.pi/agent/sessions")
        .join(pdo_harness::domain::pi_session::session_dir_name(
            &w.repo.path().join(format!(".pdo/runs/{run}/worktree")),
        ))
        .join("2026-12-04T10-00-00-000Z_sid.jsonl");
    assert_eq!(std::fs::read_to_string(&pi).unwrap(), "p\n");

    let said = |w: &World| -> Vec<TranscriptLength> {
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
    let before = said(&w).len();
    w.end.close_link();
    open(&w).await;
    let told = said(&w)[before..].to_vec();
    // The latest file of the Tentative: the mirror's length of it.
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(
        (told[0].file.as_str(), told[0].length, told[0].accepted),
        ("2026-12-04T10-00-00-000Z_sid.jsonl", 2, false)
    );
}

/// A Runner of protocol 2 that relays its transcripts: the length the daemon
/// says at a new link goes in protocol 2, like every frame of that link.
#[tokio::test(flavor = "multi_thread")]
async fn the_length_said_at_a_new_link_goes_in_the_version_the_link_settled_on() {
    use crate::adapters::files::gzip;
    use crate::domain::contract::TranscriptDelta;

    let run = "20261130-000011-abc0011";
    let w = world();
    *w.end.protocol.lock().unwrap() = Some(2);
    *w.end.revision.lock().unwrap() = crate::domain::contract::PROTOCOL_REVISION;
    assigned(&w, run);
    let key = AttemptKey::new(run, "n", 1, 1);
    let open = |w: &World| {
        let registry = w.registry.clone();
        let key = key.clone();
        async move {
            tokio::task::spawn_blocking(move || {
                let _ = registry.inventory(&[(key, "s".into())]);
            })
            .await
            .unwrap();
        }
    };
    open(&w).await;
    w.end
        .send_from_runner(FromRunner::TranscriptDelta(TranscriptDelta {
            key: key.clone(),
            harness: "claude".into(),
            working_dir: PathBuf::from(format!("/runner/{run}/.pdo/runs/{run}/worktree")),
            file: "sid.jsonl".into(),
            offset: 0,
            restart: false,
            gzip: gzip(b"a\n"),
        }));
    w.end.close_link();
    w.end.stamps.lock().unwrap().clear();
    open(&w).await;
    let told = w
        .end
        .others
        .lock()
        .unwrap()
        .iter()
        .filter(|m| matches!(m, ToRunner::TranscriptLength(l) if !l.accepted))
        .count();
    assert!(told >= 1, "the mirror's length is said at the new link");
    let stamps = w.end.stamps.lock().unwrap().clone();
    assert!(
        stamps.iter().all(|p| *p == 2),
        "every frame is readable by a Runner of protocol 2: {stamps:?}"
    );
}
