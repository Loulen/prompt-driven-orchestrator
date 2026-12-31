//! The last delta of a Tentative (protocol revision 8, CORE-581). The Fin de
//! nœud ships the transcript while the session still runs: what the harness
//! writes after it (the result of `pdo complete`, read once the daemon
//! answered) was lost. At the reap of the session, the Runner lets the file
//! settle, stops the session, reads the file again and sends what it gained
//! past what the Fin de nœud shipped, in one delta marked `last`. A session
//! reaped without a Fin de nœud (its Run set aside, CORE-763) has the rest of
//! its transcript relayed instead.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use tracing::{debug, warn};

use super::{read_range, TranscriptRelay};
use crate::adapters::files;
use crate::domain::contract::{AttemptKey, FromRunner, TranscriptDelta, MAX_DELTA_BYTES};

/// How long the transcript stays unchanged before the session is stopped.
const QUIET: Duration = Duration::from_millis(300);

/// The longest the reap waits for the transcript to settle.
const SETTLE_AT_MOST: Duration = Duration::from_secs(2);

/// How often the file is measured while it settles.
const POLL: Duration = Duration::from_millis(50);

/// The longest the Runner waits, once the session is stopped, for its
/// processes to exit: what the harness writes in stopping goes too.
const EXIT_AT_MOST: Duration = Duration::from_secs(2);

/// The longest a reap waits for the daemon to hold the whole transcript of a
/// session that sent no Fin de nœud.
const RELAYED_AT_MOST: Duration = Duration::from_secs(3);

/// What a Fin de nœud shipped of a Tentative's transcript.
#[derive(Debug, Clone)]
pub(crate) struct Closing {
    /// The harness that writes the file.
    pub(crate) harness: String,
    /// The Tentative's working directory, as the Runner names it.
    pub(crate) working_dir: PathBuf,
    /// The file on the Runner's disk.
    pub(crate) path: PathBuf,
    /// Its name relative to the conversation directory.
    pub(crate) file: String,
    /// Its bytes the Fin de nœud carried.
    pub(crate) shipped: u64,
}

/// A node's iteration: `(run, node, iter)`, what a reap names.
pub(crate) type Iteration<'a> = (&'a str, &'a str, i64);

/// The processes of the session a reap stops: `tree` lists them before it,
/// `exited` tells when they all ended.
pub(crate) struct Stopping<'a> {
    pub(crate) tree: &'a dyn Fn() -> Vec<u32>,
    pub(crate) exited: &'a dyn Fn(&[u32]) -> bool,
}

impl TranscriptRelay {
    /// Send a last delta (`true`) to the daemon of the current link, or not.
    pub(crate) fn enable_last(&self, on: bool) {
        self.last_on.store(on, std::sync::atomic::Ordering::SeqCst);
    }

    fn last_enabled(&self) -> bool {
        self.last_on.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Tentative `key`'s Fin de nœud shipped `closing`: its last delta
    /// starts there.
    /// A later Fin de nœud of the iteration supersedes an earlier one.
    pub(crate) fn close(&self, key: &AttemptKey, closing: Closing) {
        let mut all = self.closing();
        all.retain(|k, _| !of(k, (&key.run_id, &key.node_id, key.iter)));
        all.insert(key.clone(), closing);
    }

    /// Reap `at` through `reap` (it stops the session), then send its last
    /// delta through `send`: before the reap, the transcript settles, at
    /// most [`SETTLE_AT_MOST`]; after it, the session's processes exit, at
    /// most [`EXIT_AT_MOST`], so what the harness writes in stopping (pi's
    /// aborted message) goes too. Without a Fin de nœud, what the transcript
    /// under `home` gained is relayed, for a Run that leaves this Runner.
    pub(crate) fn around_reap<R>(
        &self,
        home: &Path,
        at: Iteration<'_>,
        send: &dyn Fn(&FromRunner) -> bool,
        stopping: Stopping<'_>,
        reap: impl FnOnce() -> R,
    ) -> R {
        self.settle(at, QUIET, SETTLE_AT_MOST);
        let tree = if self.watches(at) || self.follows(at) {
            (stopping.tree)()
        } else {
            Vec::new()
        };
        let reaped = reap();
        wait_exited(&tree, stopping.exited, EXIT_AT_MOST);
        self.send_last(at, send);
        if !self.relay_iteration(home, at, send, RELAYED_AT_MOST) {
            warn!("{at:?}: the end of its transcript may be missing in the daemon's mirror");
        }
        reaped
    }

    /// Whether a last delta of `at` follows.
    fn watches(&self, at: Iteration<'_>) -> bool {
        self.last_enabled() && self.closing().keys().any(|key| of(key, at))
    }

    /// Wait until the transcripts of `at` that a last delta follows stopped
    /// growing for `quiet` past what their Fin de nœud shipped, or `at_most`.
    pub(crate) fn settle(&self, at: Iteration<'_>, quiet: Duration, at_most: Duration) {
        if !self.last_enabled() {
            return;
        }
        let watched: Vec<(PathBuf, u64)> = self
            .closing()
            .iter()
            .filter(|(key, _)| of(key, at))
            .map(|(_, c)| (c.path.clone(), c.shipped))
            .collect();
        if watched.is_empty() {
            return;
        }
        let len = |path: &PathBuf| std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        let started = Instant::now();
        let mut lengths: Vec<u64> = watched.iter().map(|(p, _)| len(p)).collect();
        let mut changed = started;
        while started.elapsed() < at_most {
            let grown = watched.iter().zip(&lengths).all(|((_, s), l)| l > s);
            if grown && changed.elapsed() >= quiet {
                return;
            }
            std::thread::sleep(POLL);
            let now: Vec<u64> = watched.iter().map(|(p, _)| len(p)).collect();
            if now != lengths {
                lengths = now;
                changed = Instant::now();
            }
        }
    }

    /// The last delta of every Tentative of `at` whose Fin de nœud left:
    /// what its transcript gained since, at most one delta's worth. Each is
    /// forgotten, sent or not: there is only one.
    pub(crate) fn send_last(&self, at: Iteration<'_>, send: &dyn Fn(&FromRunner) -> bool) {
        let closed: Vec<(AttemptKey, Closing)> = {
            let mut closing = self.closing();
            let keys: Vec<AttemptKey> = closing.keys().filter(|k| of(k, at)).cloned().collect();
            keys.into_iter()
                .filter_map(|k| closing.remove(&k).map(|c| (k, c)))
                .collect()
        };
        if !self.last_enabled() {
            return;
        }
        for (key, c) in closed {
            let len = std::fs::metadata(&c.path).map(|m| m.len()).unwrap_or(0);
            if len <= c.shipped {
                continue;
            }
            let end = len.min(c.shipped + MAX_DELTA_BYTES);
            if end < len {
                warn!(
                    "{key}: {} gained {} bytes after its Fin de nœud, more than one delta \
                     carries: only the first {MAX_DELTA_BYTES} go",
                    c.file,
                    len - c.shipped
                );
            }
            let Ok(bytes) = read_range(&c.path, c.shipped, end) else {
                continue;
            };
            let delta = TranscriptDelta {
                key: key.clone(),
                harness: c.harness,
                working_dir: c.working_dir,
                file: c.file,
                offset: c.shipped,
                restart: false,
                gzip: files::gzip(&bytes),
                last: true,
            };
            if !send(&FromRunner::TranscriptDelta(delta)) {
                debug!("{key}: last transcript delta not sent, the link is down");
            }
        }
    }

    pub(super) fn closing(
        &self,
    ) -> std::sync::MutexGuard<'_, std::collections::HashMap<AttemptKey, Closing>> {
        self.closing.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Wait until every process of `tree` exited, at most `at_most`.
fn wait_exited(tree: &[u32], exited: &dyn Fn(&[u32]) -> bool, at_most: Duration) {
    if tree.is_empty() {
        return;
    }
    let started = Instant::now();
    while !exited(tree) {
        if started.elapsed() >= at_most {
            debug!("the session's processes {tree:?} still run after {at_most:?}");
            return;
        }
        std::thread::sleep(POLL);
    }
}

pub(super) fn of(key: &AttemptKey, (run_id, node_id, iter): Iteration<'_>) -> bool {
    key.run_id == run_id && key.node_id == node_id && key.iter == iter
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    fn key() -> AttemptKey {
        AttemptKey::new("r", "n", 1, 1)
    }

    struct Fixture {
        dir: tempfile::TempDir,
        relay: TranscriptRelay,
        sent: Mutex<Vec<TranscriptDelta>>,
    }

    impl Fixture {
        fn new(harness: &str, file: &str, shipped: &str) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join(file);
            std::fs::write(&path, shipped).unwrap();
            let relay = TranscriptRelay::default();
            relay.enable_last(true);
            relay.close(
                &key(),
                Closing {
                    harness: harness.into(),
                    working_dir: "/runner/r/worktree".into(),
                    path,
                    file: file.into(),
                    shipped: shipped.len() as u64,
                },
            );
            Self {
                dir,
                relay,
                sent: Mutex::default(),
            }
        }

        fn append(&self, file: &str, text: &str) {
            use std::io::Write;
            std::fs::OpenOptions::new()
                .append(true)
                .open(self.dir.path().join(file))
                .unwrap()
                .write_all(text.as_bytes())
                .unwrap();
        }

        fn send_last(&self, at: Iteration<'_>) -> Vec<TranscriptDelta> {
            self.relay.send_last(at, &|m| {
                if let FromRunner::TranscriptDelta(d) = m {
                    self.sent.lock().unwrap().push(d.clone());
                }
                true
            });
            std::mem::take(&mut self.sent.lock().unwrap())
        }
    }

    fn text(delta: &TranscriptDelta) -> String {
        String::from_utf8(
            crate::adapters::transcript_files::gunzip_at_most(&delta.gzip, 1 << 20).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn what_the_harness_wrote_after_the_fin_de_noeud_goes_once_as_a_last_delta() {
        for (harness, file) in [
            ("claude", "sid.jsonl"),
            ("pi", "2026-12-04T10-00-00-000Z_sid.jsonl"),
        ] {
            let f = Fixture::new(harness, file, "a\n");
            f.append(file, "result of pdo complete\n");
            assert!(f.send_last(("r", "other", 1)).is_empty(), "another node");
            let sent = f.send_last(("r", "n", 1));
            assert_eq!(sent.len(), 1, "{harness}");
            let d = &sent[0];
            assert!(d.last && !d.restart);
            assert_eq!(
                (d.harness.as_str(), d.file.as_str(), d.offset),
                (harness, file, 2)
            );
            assert_eq!(text(d), "result of pdo complete\n");
            f.append(file, "more\n");
            assert!(f.send_last(("r", "n", 1)).is_empty(), "only one");
        }
    }

    #[test]
    fn a_later_fin_de_noeud_of_the_iteration_supersedes_the_earlier_one() {
        let f = Fixture::new("claude", "sid.jsonl", "a\n");
        f.append("sid.jsonl", "b\n");
        let later = AttemptKey::new("r", "n", 1, 2);
        f.relay.close(
            &later,
            Closing {
                harness: "claude".into(),
                working_dir: "/runner/r/worktree".into(),
                path: f.dir.path().join("sid.jsonl"),
                file: "sid.jsonl".into(),
                shipped: 4,
            },
        );
        f.append("sid.jsonl", "c\n");
        let sent = f.send_last(("r", "n", 1));
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!((sent[0].key.clone(), sent[0].offset), (later, 4));
        assert_eq!(text(&sent[0]), "c\n");
    }

    #[test]
    fn nothing_gained_or_an_older_daemon_sends_no_last_delta() {
        let f = Fixture::new("claude", "sid.jsonl", "a\n");
        assert!(f.send_last(("r", "n", 1)).is_empty(), "nothing gained");

        let f = Fixture::new("claude", "sid.jsonl", "a\n");
        f.relay.enable_last(false);
        f.append("sid.jsonl", "b\n");
        assert!(f.send_last(("r", "n", 1)).is_empty(), "below revision 8");
        f.relay.enable_last(true);
        assert!(
            f.send_last(("r", "n", 1)).is_empty(),
            "forgotten all the same"
        );

        let f = Fixture::new("claude", "sid.jsonl", "a\n");
        f.append("sid.jsonl", "b\n");
        f.relay.unfollow_run("r");
        assert!(f.send_last(("r", "n", 1)).is_empty(), "a Run tidied");
    }

    #[test]
    fn what_the_harness_writes_while_it_exits_after_the_stop_goes_too() {
        let f = Fixture::new("pi", "sid.jsonl", "a\n");
        f.append("sid.jsonl", "result of pdo complete\n");
        let stopped = std::sync::atomic::AtomicBool::new(false);
        let stopped_at = Mutex::new(None::<Instant>);
        let exited = |tree: &[u32]| {
            assert_eq!(tree, [7, 8]);
            // The harness writes its aborted message 100 ms after the stop.
            let since = stopped_at.lock().unwrap().map(|t| t.elapsed());
            if since.is_some_and(|d| d >= Duration::from_millis(100)) {
                if !stopped.swap(true, std::sync::atomic::Ordering::SeqCst) {
                    f.append("sid.jsonl", "aborted\n");
                }
                return true;
            }
            false
        };
        f.relay.around_reap(
            f.dir.path(),
            ("r", "n", 1),
            &|m| {
                if let FromRunner::TranscriptDelta(d) = m {
                    f.sent.lock().unwrap().push(d.clone());
                }
                true
            },
            Stopping {
                tree: &|| vec![7, 8],
                exited: &exited,
            },
            || *stopped_at.lock().unwrap() = Some(Instant::now()),
        );
        let sent = std::mem::take(&mut *f.sent.lock().unwrap());
        assert_eq!(sent.len(), 1);
        assert_eq!(text(&sent[0]), "result of pdo complete\naborted\n");

        // No last delta to follow: the session's processes are not looked at.
        let f = Fixture::new("pi", "sid.jsonl", "a\n");
        f.relay.around_reap(
            f.dir.path(),
            ("r", "other", 1),
            &|_| true,
            Stopping {
                tree: &|| panic!("not listed"),
                exited: &|_| panic!("not waited for"),
            },
            || (),
        );
    }

    #[test]
    fn a_process_that_never_exits_is_waited_for_a_bounded_time() {
        let started = Instant::now();
        wait_exited(&[1], &|_| false, Duration::from_millis(150));
        let waited = started.elapsed();
        assert!(waited >= Duration::from_millis(150) && waited < Duration::from_secs(2));
        let started = Instant::now();
        wait_exited(
            &[],
            &|_| panic!("nothing to wait for"),
            Duration::from_secs(5),
        );
        assert!(started.elapsed() < Duration::from_millis(50));
    }

    #[test]
    fn the_reap_waits_for_the_transcript_to_settle_then_stops_the_session() {
        let f = Fixture::new("claude", "sid.jsonl", "a\n");
        let path = f.dir.path().join("sid.jsonl");
        let writer = {
            let path = path.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(150));
                use std::io::Write;
                std::fs::OpenOptions::new()
                    .append(true)
                    .open(path)
                    .unwrap()
                    .write_all(b"late\n")
                    .unwrap();
            })
        };
        let started = Instant::now();
        f.relay.settle(
            ("r", "n", 1),
            Duration::from_millis(100),
            Duration::from_secs(5),
        );
        let waited = started.elapsed();
        writer.join().unwrap();
        assert!(
            waited >= Duration::from_millis(250),
            "waited for the write: {waited:?}"
        );
        assert!(waited < Duration::from_secs(4), "then settled: {waited:?}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "a\nlate\n");

        // Nothing written: bounded.
        let f = Fixture::new("claude", "sid.jsonl", "a\n");
        let started = Instant::now();
        f.relay.settle(
            ("r", "n", 1),
            Duration::from_millis(10),
            Duration::from_millis(200),
        );
        assert!(started.elapsed() < Duration::from_secs(2));
        // Nothing to wait for: at once.
        let started = Instant::now();
        f.relay.settle(
            ("r", "x", 1),
            Duration::from_secs(5),
            Duration::from_secs(5),
        );
        assert!(started.elapsed() < Duration::from_millis(100));
    }
}
