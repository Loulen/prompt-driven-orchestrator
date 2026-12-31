//! The transcript of a live session relayed whole, before its Run may leave
//! this Runner (CORE-763). The beats leave the daemon's mirror a few seconds
//! late, and it drops the deltas of a Run that left: what was said last would
//! be lost with the session. So the Runner waits here until the daemon
//! confirmed all of it, which a delta sent does not tell: the first one of a
//! resumed Tentative is refused, the mirror holding the conversation already.

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use super::last::{of, Iteration};
use super::{relay_one, resolve, Cursor, Followed, TranscriptRelay, FLUSH_MAX_DELTAS};
use crate::domain::contract::{AttemptKey, FromRunner};

/// How often the daemon's answers are looked at.
const POLL: Duration = Duration::from_millis(20);

impl TranscriptRelay {
    /// The transcript of conversation `session_id` of `run_id`, as it stands
    /// now, in the daemon's mirror within `at_most`: whether it is. `true` too
    /// when this Runner relays none of it.
    pub(crate) fn relay_conversation(
        &self,
        home: &Path,
        (run_id, session_id): (&str, &str),
        send: &dyn Fn(&FromRunner) -> bool,
        at_most: Duration,
    ) -> bool {
        let its = |key: &AttemptKey, f: &Followed| {
            key.run_id == run_id && f.session_id.as_deref() == Some(session_id)
        };
        self.relay_whole(home, &its, send, at_most)
    }

    /// [`Self::relay_conversation`] of the live Tentatives of iteration `at`.
    pub(crate) fn relay_iteration(
        &self,
        home: &Path,
        at: Iteration<'_>,
        send: &dyn Fn(&FromRunner) -> bool,
        at_most: Duration,
    ) -> bool {
        self.relay_whole(home, &|key, _| of(key, at), send, at_most)
    }

    /// Whether the transcript of a live Tentative of `at` is relayed.
    pub(super) fn follows(&self, at: Iteration<'_>) -> bool {
        self.enabled() && self.followed().keys().any(|key| of(key, at))
    }

    fn relay_whole(
        &self,
        home: &Path,
        wanted: &dyn Fn(&AttemptKey, &Followed) -> bool,
        send: &dyn Fn(&FromRunner) -> bool,
        at_most: Duration,
    ) -> bool {
        if !self.enabled() {
            return true;
        }
        let started = Instant::now();
        // The length each file had first: an agent at work writes on.
        let mut goals: HashMap<AttemptKey, u64> = HashMap::new();
        loop {
            let mut whole = true;
            // Released between two looks: the daemon's answers take it.
            for (key, f) in self.followed().iter_mut().filter(|(k, f)| wanted(k, f)) {
                let Some(len) = resolve(home, f)
                    .and_then(|(path, _)| std::fs::metadata(path).ok())
                    .map(|meta| meta.len())
                else {
                    continue;
                };
                let goal = len.min(*goals.entry(key.clone()).or_insert(len));
                for _ in 0..FLUSH_MAX_DELTAS {
                    if !relay_one(home, key, f, send, Cursor::next_now) {
                        break;
                    }
                }
                whole &= f.file.as_ref().is_some_and(|(_, c)| c.holds(goal));
            }
            if whole {
                return true;
            }
            if started.elapsed() >= at_most {
                return false;
            }
            std::thread::sleep(POLL);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use pdo_harness::domain::claude_transcript::encode_working_dir;

    use super::*;
    use crate::domain::contract::{
        MirrorVerdict, TranscriptDelta, TranscriptLength, MAX_DELTA_BYTES,
    };

    const LONG: Duration = Duration::from_secs(20);

    /// A Runner whose conversation `sid` holds `on_runner`, and a daemon whose
    /// mirror starts at `mirror` and answers as the real one, on its own thread.
    struct Fixture {
        home: tempfile::TempDir,
        relay: TranscriptRelay,
    }

    impl Fixture {
        fn new(on_runner: &str) -> Self {
            let home = tempfile::tempdir().unwrap();
            let working_dir = home.path().join("runs/r/worktree");
            let folder = home
                .path()
                .join(".claude/projects")
                .join(encode_working_dir(&working_dir));
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("sid.jsonl"), on_runner).unwrap();
            let relay = TranscriptRelay::default();
            relay.enable(true);
            let key = AttemptKey::new("r", "n", 1, 1);
            relay.follow(&key, "claude", &working_dir, Some("sid"));
            Self { home, relay }
        }

        /// `relay` run against that daemon: whether it said whole, and the
        /// mirror after it.
        fn against(
            &self,
            mirror: &str,
            relay: impl Fn(&TranscriptRelay, &Path, &dyn Fn(&FromRunner) -> bool) -> bool,
        ) -> (bool, String) {
            let (tx, rx) = mpsc::channel::<TranscriptDelta>();
            std::thread::scope(|scope| {
                let daemon = scope.spawn(move || {
                    let mut held = mirror.as_bytes().to_vec();
                    for d in rx {
                        let verdict = MirrorVerdict::rule(held.len() as u64, d.offset, d.restart);
                        if verdict == MirrorVerdict::Replace {
                            held.clear();
                        }
                        if verdict != MirrorVerdict::Refuse {
                            let max = MAX_DELTA_BYTES;
                            held.extend(
                                crate::adapters::transcript_files::gunzip_at_most(&d.gzip, max)
                                    .unwrap(),
                            );
                        }
                        self.relay.told(&TranscriptLength {
                            key: d.key,
                            file: d.file,
                            length: held.len() as u64,
                            accepted: verdict != MirrorVerdict::Refuse,
                            restart: d.restart,
                        });
                    }
                    String::from_utf8(held).unwrap()
                });
                let whole = relay(&self.relay, self.home.path(), &|m| {
                    if let FromRunner::TranscriptDelta(d) = m {
                        tx.send(d.clone()).unwrap();
                    }
                    true
                });
                drop(tx);
                (whole, daemon.join().unwrap())
            })
        }
    }

    #[test]
    fn a_conversation_is_whole_in_the_mirror_wherever_the_mirror_starts_from() {
        let long = "x".repeat(MAX_DELTA_BYTES as usize * 10 + 7);
        for (on_runner, mirror) in [
            ("a\nb\n", ""),
            // Resumed: the mirror holds the conversation already.
            ("a\nb\n", "a\n"),
            ("a\nb\n", "a\nb\n"),
            (long.as_str(), ""),
        ] {
            let f = Fixture::new(on_runner);
            let (whole, held) = f.against(mirror, |relay, home, send| {
                relay.relay_conversation(home, ("r", "sid"), send, LONG)
            });
            assert!(whole);
            assert!(held == on_runner, "{} bytes held", held.len());
            let f = Fixture::new(on_runner);
            let (whole, held) = f.against(mirror, |relay, home, send| {
                relay.relay_iteration(home, ("r", "n", 1), send, LONG)
            });
            assert!(whole && held == on_runner, "{} bytes held", held.len());
        }
    }

    #[test]
    fn a_daemon_that_does_not_answer_is_waited_for_a_bounded_time() {
        let f = Fixture::new("a\n");
        let short = Duration::from_millis(100);
        let started = Instant::now();
        let to = ("r", "sid");
        assert!(!f
            .relay
            .relay_conversation(f.home.path(), to, &|_| true, short));
        assert!(started.elapsed() >= short);
    }

    #[test]
    fn nothing_to_relay_is_whole_at_once() {
        let nothing = |_: &FromRunner| panic!("nothing is sent");
        let f = Fixture::new("a\n");
        let home = f.home.path();
        for other in [("r", "other"), ("r2", "sid")] {
            assert!(f.relay.relay_conversation(home, other, &nothing, LONG));
        }
        assert!(f.relay.relay_iteration(home, ("r", "n", 2), &nothing, LONG));
        // A daemon without the revision.
        f.relay.enable(false);
        assert!(f
            .relay
            .relay_conversation(home, ("r", "sid"), &nothing, LONG));
    }
}
