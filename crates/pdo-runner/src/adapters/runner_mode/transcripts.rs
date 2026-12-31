//! The Runner's end of the Relais de transcript (protocol revision 1): it
//! follows the transcript file of every live Tentative — the one its harness
//! resolves — and sends what it gains as deltas by offset, at most one per
//! beat and per Tentative, compressed. Only to a daemon that said it speaks
//! the revision at the opening of the current link.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use pdo_sandbox::adapters::staging::stores::HarnessStores;
use tracing::{debug, info};

use crate::adapters::files;
use crate::domain::contract::{
    AttemptKey, Chunk, Cursor, FileIdentity, FromRunner, TranscriptDelta, TranscriptLength,
    MAX_DELTA_BYTES,
};

mod last;
mod whole;
pub(crate) use last::{Closing, Stopping};

/// One Tentative followed.
struct Followed {
    harness: String,
    working_dir: PathBuf,
    session_id: Option<String>,
    /// The file relayed (relative to the conversation directory) and where
    /// the Runner is in it.
    file: Option<(String, Cursor)>,
}

/// What the Runner relays.
#[derive(Default)]
pub(crate) struct TranscriptRelay {
    /// The daemon of the current link speaks the revision.
    on: AtomicBool,
    followed: Mutex<HashMap<AttemptKey, Followed>>,
    /// The daemon of the current link takes a last delta (revision 8).
    last_on: AtomicBool,
    /// The Tentatives whose Fin de nœud left, until their last delta: what
    /// it shipped of their transcript.
    closing: Mutex<HashMap<AttemptKey, Closing>>,
}

impl TranscriptRelay {
    /// Relay (`true`) to the daemon of the current link, or not. A new
    /// link sends again at once what the old one left unanswered
    /// ([`Cursor::relink`]).
    pub(crate) fn enable(&self, on: bool) {
        if on {
            for f in self.followed().values_mut() {
                if let Some((_, cursor)) = &mut f.file {
                    cursor.relink();
                }
            }
        }
        self.on.store(on, Ordering::SeqCst);
    }

    pub(crate) fn enabled(&self) -> bool {
        self.on.load(Ordering::SeqCst)
    }

    /// Follow Tentative `key`'s transcript. A Tentative followed already (a
    /// resume) keeps its position.
    pub(crate) fn follow(
        &self,
        key: &AttemptKey,
        harness: &str,
        working_dir: &Path,
        session_id: Option<&str>,
    ) {
        let mut followed = self.followed();
        let entry = followed.entry(key.clone()).or_insert_with(|| Followed {
            harness: harness.to_string(),
            working_dir: working_dir.to_path_buf(),
            session_id: None,
            file: None,
        });
        entry.harness = harness.to_string();
        entry.working_dir = working_dir.to_path_buf();
        if session_id.is_some() {
            entry.session_id = session_id.map(String::from);
        }
    }

    /// Stop following `key`: its Fin de nœud carries the whole transcript,
    /// or its session is gone.
    pub(crate) fn unfollow(&self, key: &AttemptKey) {
        self.followed().remove(key);
    }

    /// Stop following every Tentative of `run_id`, and send none of them a
    /// last delta.
    pub(crate) fn unfollow_run(&self, run_id: &str) {
        self.followed().retain(|key, _| key.run_id != run_id);
        self.closing().retain(|key, _| key.run_id != run_id);
    }

    /// The daemon's answer to a delta.
    pub(crate) fn told(&self, answer: &TranscriptLength) {
        let mut followed = self.followed();
        let Some(Followed {
            file: Some((file, cursor)),
            ..
        }) = followed.get_mut(&answer.key)
        else {
            return;
        };
        if *file == answer.file {
            if !answer.accepted {
                info!(
                    "{}: the daemon refused a transcript delta of {file}: sending again from \
                     its length, {} bytes",
                    answer.key, answer.length
                );
            }
            cursor.told(answer);
        }
    }

    /// One beat: at most one delta per followed Tentative, through `send`
    /// (`false` when the link did not take it). Holds the followed
    /// Tentatives meanwhile, so that a delta and the Fin de nœud of its
    /// Tentative go out in this order.
    pub(crate) fn beat(&self, home: &Path, send: &dyn Fn(&FromRunner) -> bool) {
        if !self.enabled() {
            return;
        }
        let mut followed = self.followed();
        for (key, f) in followed.iter_mut() {
            relay_one(home, key, f, send, Cursor::next);
        }
    }

    /// Everything the transcript of `(run_id, node_id)`'s live Tentative
    /// gained, sent now rather than at the next beat (CORE-532): called
    /// before an agent's turn-end call is relayed, so that the daemon, which
    /// applies a delta before the calls after it, reads that turn end (its
    /// background work open or closed) in its mirror and not a beat late.
    pub(crate) fn flush(
        &self,
        home: &Path,
        (run_id, node_id): (&str, &str),
        send: &dyn Fn(&FromRunner) -> bool,
    ) {
        if !self.enabled() {
            return;
        }
        let mut followed = self.followed();
        for (key, f) in followed.iter_mut() {
            if key.run_id != run_id || key.node_id != node_id {
                continue;
            }
            // A file larger than one delta goes in several; bounded, a link
            // that does not take them leaves the rest to the beats.
            for _ in 0..FLUSH_MAX_DELTAS {
                if !relay_one(home, key, f, send, Cursor::next_now) {
                    break;
                }
            }
        }
    }

    fn followed(&self) -> std::sync::MutexGuard<'_, HashMap<AttemptKey, Followed>> {
        self.followed.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The most deltas a [`TranscriptRelay::flush`] sends for one Tentative.
const FLUSH_MAX_DELTAS: usize = 8;

/// How a [`Cursor`] tells what to send: at a beat, or out of the beats.
type NextChunk = fn(&mut Cursor, u64, Option<FileIdentity>, u64) -> Option<Chunk>;

/// At most one delta of `f`'s transcript through `send`, its chunk told by
/// `next`: whether one went out.
fn relay_one(
    home: &Path,
    key: &AttemptKey,
    f: &mut Followed,
    send: &dyn Fn(&FromRunner) -> bool,
    next: NextChunk,
) -> bool {
    let Some((path, file)) = resolve(home, f) else {
        return false;
    };
    let (name, cursor) = match &mut f.file {
        Some((name, cursor)) if *name == file => (name.clone(), cursor),
        slot => {
            let (name, cursor) = slot.insert((file, Cursor::default()));
            (name.clone(), cursor)
        }
    };
    let Ok(meta) = std::fs::metadata(&path) else {
        return false;
    };
    let Some(chunk) = next(cursor, meta.len(), identity(&meta), MAX_DELTA_BYTES) else {
        return false;
    };
    let Ok(bytes) = read_range(&path, chunk.offset, chunk.end) else {
        return false;
    };
    let delta = TranscriptDelta {
        key: key.clone(),
        harness: f.harness.clone(),
        working_dir: f.working_dir.clone(),
        file: name,
        offset: chunk.offset,
        restart: chunk.restart,
        gzip: files::gzip(&bytes),
        last: false,
    };
    if send(&FromRunner::TranscriptDelta(delta)) {
        cursor.sent(chunk);
        true
    } else {
        debug!("{key}: transcript delta not sent, the link is down");
        false
    }
}

/// The file the harness resolves for `f`, and its name relative to the
/// conversation directory of its working directory (`claude`'s project
/// directory, `pi`'s session folder); `None` when it is not written yet, or
/// lives elsewhere (a harness whose store does not follow the working
/// directory: not relayed).
fn resolve(home: &Path, f: &Followed) -> Option<(PathBuf, String)> {
    let claude_root = home.join(".claude").join("projects");
    let stores = HarnessStores::from_home(home);
    let store = stores.root_for(&f.harness, &claude_root);
    let path = pdo_harness::adapters::transcripts::resolve_transcript(
        &f.harness,
        store,
        &f.working_dir,
        f.session_id.as_deref(),
    )?;
    let conversation = store.join(pdo_harness::adapters::transcripts::conversation_dir_name(
        &f.harness,
        &f.working_dir,
    )?);
    let name = path
        .strip_prefix(&conversation)
        .ok()?
        .to_string_lossy()
        .to_string();
    Some((path, name))
}

#[cfg(unix)]
fn identity(meta: &std::fs::Metadata) -> Option<FileIdentity> {
    use std::os::unix::fs::MetadataExt;
    Some(FileIdentity {
        device: meta.dev(),
        inode: meta.ino(),
    })
}

#[cfg(not(unix))]
fn identity(_: &std::fs::Metadata) -> Option<FileIdentity> {
    None
}

fn read_range(path: &Path, from: u64, to: u64) -> std::io::Result<Vec<u8>> {
    let mut file = std::fs::File::open(path)?;
    file.seek(SeekFrom::Start(from))?;
    let mut bytes = Vec::with_capacity((to - from) as usize);
    file.take(to - from).read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use pdo_harness::domain::claude_transcript::encode_working_dir;

    use super::*;

    fn key() -> AttemptKey {
        AttemptKey::new("r", "n", 1, 1)
    }

    struct Fixture {
        home: tempfile::TempDir,
        working_dir: PathBuf,
        relay: TranscriptRelay,
        sent: Mutex<Vec<TranscriptDelta>>,
    }

    impl Fixture {
        fn new() -> Self {
            let home = tempfile::tempdir().unwrap();
            let working_dir = home.path().join("runs/r/worktree");
            let relay = TranscriptRelay::default();
            relay.enable(true);
            relay.follow(&key(), "claude", &working_dir, Some("sid"));
            Self {
                home,
                working_dir,
                relay,
                sent: Mutex::default(),
            }
        }

        fn transcript(&self) -> PathBuf {
            self.home
                .path()
                .join(".claude/projects")
                .join(encode_working_dir(&self.working_dir))
                .join("sid.jsonl")
        }

        fn write(&self, text: &str) {
            let path = self.transcript();
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        /// One beat; what it sent.
        fn beat(&self) -> Vec<TranscriptDelta> {
            let before = self.sent.lock().unwrap().len();
            self.relay.beat(self.home.path(), &|message| {
                if let FromRunner::TranscriptDelta(d) = message {
                    self.sent.lock().unwrap().push(d.clone());
                }
                true
            });
            self.sent.lock().unwrap()[before..].to_vec()
        }

        /// One flush of `(run_id, node_id)`; what it sent.
        fn flush(&self, run_id: &str, node_id: &str) -> Vec<TranscriptDelta> {
            let before = self.sent.lock().unwrap().len();
            self.relay
                .flush(self.home.path(), (run_id, node_id), &|message| {
                    if let FromRunner::TranscriptDelta(d) = message {
                        self.sent.lock().unwrap().push(d.clone());
                    }
                    true
                });
            self.sent.lock().unwrap()[before..].to_vec()
        }
    }

    fn text(delta: &TranscriptDelta) -> String {
        String::from_utf8(
            crate::adapters::transcript_files::gunzip_at_most(&delta.gzip, 1 << 20).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn nothing_is_relayed_before_the_file_exists_nor_to_a_daemon_without_the_revision() {
        let f = Fixture::new();
        assert!(f.beat().is_empty());
        f.write("a\n");
        f.relay.enable(false);
        assert!(f.beat().is_empty());
        f.relay.enable(true);
        let sent = f.beat();
        assert_eq!(sent.len(), 1);
        assert_eq!((sent[0].file.as_str(), sent[0].offset), ("sid.jsonl", 0));
        assert_eq!(text(&sent[0]), "a\n");
        assert_eq!(sent[0].working_dir, f.working_dir);
    }

    /// CORE-532: a turn end is relayed with all its transcript before it,
    /// not a beat later, and only that node's.
    #[test]
    fn a_flush_sends_all_the_node_gained_and_nothing_of_another() {
        let f = Fixture::new();
        f.write("a\n");
        f.beat();
        let other = AttemptKey::new("r", "other", 1, 1);
        f.relay
            .follow(&other, "claude", &f.working_dir, Some("sid"));
        let gained = "b".repeat(MAX_DELTA_BYTES as usize + 10);
        f.write(&format!("a\n{gained}"));

        let sent = f.flush("r", "n");
        assert_eq!(sent.len(), 2, "more than one delta's worth");
        assert!(sent.iter().all(|d| d.key == key()));
        assert_eq!((sent[0].offset, sent[1].offset), (2, 2 + MAX_DELTA_BYTES));
        assert_eq!(format!("{}{}", text(&sent[0]), text(&sent[1])), gained);
        assert!(f.flush("r", "n").is_empty(), "nothing new");
        assert!(f.flush("r", "nobody").is_empty());
        f.relay.enable(false);
        f.write("a\nc\n");
        assert!(f.flush("r", "n").is_empty(), "no revision, no flush");
    }

    #[test]
    fn what_the_file_gains_is_sent_from_where_the_last_delta_ended() {
        let f = Fixture::new();
        f.write("a\n");
        f.beat();
        assert!(f.beat().is_empty(), "nothing new");
        f.write("a\nb\n");
        let sent = f.beat();
        assert_eq!(sent[0].offset, 2);
        assert_eq!(text(&sent[0]), "b\n");
    }

    #[test]
    fn a_refusal_sends_again_from_the_length_the_daemon_knows() {
        let f = Fixture::new();
        f.write("a\nb\n");
        f.beat();
        f.relay.told(&TranscriptLength {
            key: key(),
            file: "sid.jsonl".into(),
            length: 2,
            accepted: false,
            restart: false,
        });
        let sent = f.beat();
        assert_eq!(sent[0].offset, 2);
        assert_eq!(text(&sent[0]), "b\n");
    }

    #[test]
    fn a_tentative_no_longer_followed_sends_nothing() {
        let f = Fixture::new();
        f.write("a\n");
        f.relay.unfollow(&key());
        assert!(f.beat().is_empty());
        f.relay
            .follow(&key(), "claude", &f.working_dir, Some("sid"));
        f.relay.unfollow_run("r");
        assert!(f.beat().is_empty());
    }

    #[test]
    fn a_delta_the_link_did_not_take_is_sent_again() {
        let f = Fixture::new();
        f.write("a\n");
        f.relay.beat(f.home.path(), &|_| false);
        let sent = f.beat();
        assert_eq!(sent[0].offset, 0);
    }

    #[test]
    fn a_harness_whose_store_does_not_follow_the_working_directory_is_not_relayed() {
        let f = Fixture::new();
        f.relay
            .follow(&key(), "copilot", &f.working_dir, Some("sid"));
        let events = f
            .home
            .path()
            .join(".copilot/session-state/sid/events.jsonl");
        std::fs::create_dir_all(events.parent().unwrap()).unwrap();
        std::fs::write(events, "{}\n").unwrap();
        assert!(f.beat().is_empty());
    }

    #[test]
    fn a_pi_session_is_relayed_from_its_folder_named_after_the_working_directory() {
        let f = Fixture::new();
        f.relay.follow(&key(), "pi", &f.working_dir, Some("sid"));
        let folder = pdo_harness::domain::pi_session::session_dir_name(&f.working_dir);
        let session = f
            .home
            .path()
            .join(".pi/agent/sessions")
            .join(&folder)
            .join("2026-12-04T10-00-00-000Z_sid.jsonl");
        std::fs::create_dir_all(session.parent().unwrap()).unwrap();
        std::fs::write(&session, "{\"type\":\"session\"}\n").unwrap();
        let sent = f.beat();
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0].harness, "pi");
        assert_eq!(sent[0].file, "2026-12-04T10-00-00-000Z_sid.jsonl");
        assert_eq!(text(&sent[0]), "{\"type\":\"session\"}\n");
    }
}
