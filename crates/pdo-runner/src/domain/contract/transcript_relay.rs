//! The Relais de transcript (protocol revision 1): while a Tentative runs on
//! a provided Runner, the Runner follows its transcript file and sends what
//! it adds as **deltas by offset**; the daemon adds them to its mirror of the
//! Run's transcripts, where every read already looks.
//!
//! Best-effort: a delta lost is sent again from the last length the daemon
//! confirmed. A delta whose offset does not follow the mirror's length is
//! refused with that length, and the Runner goes on from there; a delta is
//! therefore idempotent. A file truncated or rewritten is sent again from its
//! start, replacing the mirror's copy. The Fin de nœud still carries the
//! whole transcript, which replaces the mirror's: it is the reference.
//!
//! Pure: the messages, the daemon's ruling ([`MirrorVerdict::rule`]) and the
//! Runner's position in one file ([`Cursor`]).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::codec::b64;
use super::AttemptKey;

/// The most bytes of a file one delta carries, before compression: a long
/// transcript catches up over several beats, and the daemon refuses more.
pub const MAX_DELTA_BYTES: u64 = 1024 * 1024;

/// What a Runner adds to one transcript file of a live Tentative.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranscriptDelta {
    pub key: AttemptKey,
    /// The harness that writes the file.
    pub harness: String,
    /// The Tentative's working directory, as the Runner names it: the
    /// harness's conversation directory derives from it.
    pub working_dir: PathBuf,
    /// The file, relative to that conversation directory (`<id>.jsonl`).
    pub file: String,
    /// Where the bytes start in the file.
    pub offset: u64,
    /// The file was truncated or rewritten: the bytes start it again, from
    /// offset 0, and replace the mirror's copy.
    #[serde(default)]
    pub restart: bool,
    /// The bytes, gzip-compressed.
    #[serde(with = "b64", default)]
    pub gzip: Vec<u8>,
    /// The last delta of the Tentative (revision 8): sent once its session
    /// stopped, from the length its Fin de nœud shipped. The daemon takes
    /// one, after that Fin de nœud, then closes the Tentative.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub last: bool,
}

/// The daemon's answer to a [`TranscriptDelta`]: the length its mirror of the
/// file has now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranscriptLength {
    pub key: AttemptKey,
    pub file: String,
    pub length: u64,
    /// The delta was applied; `false`: refused, its offset did not follow
    /// `length`.
    pub accepted: bool,
    /// The delta answered was a restart ([`TranscriptDelta::restart`]).
    #[serde(default)]
    pub restart: bool,
}

/// What the daemon does with a delta, given its mirror's length of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MirrorVerdict {
    /// Add the bytes at the end.
    Append,
    /// Replace the file with the bytes (a restart).
    Replace,
    /// Leave the file; answer its length.
    Refuse,
}

impl MirrorVerdict {
    /// The ruling on a delta at `offset` (a `restart` or not) for a mirror's
    /// copy of `mirror_len` bytes.
    pub fn rule(mirror_len: u64, offset: u64, restart: bool) -> Self {
        match (restart, offset) {
            (true, 0) => MirrorVerdict::Replace,
            (true, _) => MirrorVerdict::Refuse,
            (false, offset) if offset == mirror_len => MirrorVerdict::Append,
            (false, _) => MirrorVerdict::Refuse,
        }
    }
}

/// Which file a path is, beyond its name: a file replaced under the same
/// name (rewritten) is another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileIdentity {
    pub device: u64,
    pub inode: u64,
}

/// A piece of the file to send: `offset..end`, a restart or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chunk {
    pub offset: u64,
    pub end: u64,
    pub restart: bool,
}

/// How many beats of the relay a delta waits for its answer before the
/// Runner sends again from the last confirmed length. Each send left
/// unanswered doubles the wait, up to [`MAX_UNCONFIRMED_BEATS`]: a daemon that
/// never answers is not flooded.
pub const UNCONFIRMED_BEATS: u32 = 3;

/// The longest wait for an answer, in beats.
pub const MAX_UNCONFIRMED_BEATS: u32 = 60;

/// The Runner's position in one transcript file: what it sent, what the
/// daemon confirmed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cursor {
    sent: u64,
    confirmed: u64,
    /// The file is to be sent again from its start, until the daemon
    /// confirms a restart.
    restart: bool,
    /// The restart went out, unconfirmed yet.
    restart_sent: bool,
    identity: Option<FileIdentity>,
    /// Beats since a delta went unconfirmed.
    waiting: u32,
    /// Sends again in a row without an answer.
    unanswered: u32,
}

impl Cursor {
    /// What to send at this beat for a file of `len` bytes, at most `max`
    /// of them; `None` when nothing is new.
    pub fn next(&mut self, len: u64, identity: Option<FileIdentity>, max: u64) -> Option<Chunk> {
        self.observe(len, identity);
        if self.sent > self.confirmed || self.restart_sent {
            self.waiting += 1;
            let patience = UNCONFIRMED_BEATS
                .saturating_mul(1 << self.unanswered.min(5))
                .min(MAX_UNCONFIRMED_BEATS);
            if self.waiting > patience {
                self.sent = if self.restart { 0 } else { self.confirmed };
                self.restart_sent = false;
                self.waiting = 0;
                self.unanswered += 1;
            }
        }
        self.chunk(len, max)
    }

    /// [`Self::next`] out of the beats (CORE-532, a flush before a turn end
    /// is relayed): no beat counts toward the patience of what is
    /// unconfirmed.
    pub fn next_now(
        &mut self,
        len: u64,
        identity: Option<FileIdentity>,
        max: u64,
    ) -> Option<Chunk> {
        self.observe(len, identity);
        self.chunk(len, max)
    }

    /// The file is now `len` bytes, of `identity`: a replaced or shrunk one
    /// is sent again from its start.
    fn observe(&mut self, len: u64, identity: Option<FileIdentity>) {
        let replaced = self.identity.is_some() && identity.is_some() && identity != self.identity;
        if identity.is_some() {
            self.identity = identity;
        }
        if replaced || len < self.sent.max(self.confirmed) {
            *self = Cursor {
                restart: true,
                identity: self.identity,
                ..Cursor::default()
            };
        }
    }

    fn chunk(&self, len: u64, max: u64) -> Option<Chunk> {
        // Nothing follows a restart before the daemon took it: appended to
        // the copy it replaces, it would be wrong.
        if self.restart_sent {
            return None;
        }
        let restart = self.restart;
        if self.sent >= len && !restart {
            return None;
        }
        Some(Chunk {
            offset: self.sent,
            end: len.min(self.sent.saturating_add(max.max(1))),
            restart,
        })
    }

    /// `chunk` went out on the link.
    pub fn sent(&mut self, chunk: Chunk) {
        self.sent = chunk.end;
        self.restart_sent |= chunk.restart;
    }

    /// The daemon's answer.
    pub fn told(&mut self, answer: &TranscriptLength) {
        if self.restart {
            // Only the restart's own answer counts: an older one speaks of
            // the file before it was replaced.
            if answer.restart && answer.accepted {
                self.restart = false;
                self.restart_sent = false;
                self.unanswered = 0;
                self.confirmed = answer.length;
                self.settle();
            }
            return;
        }
        if answer.restart {
            return;
        }
        self.unanswered = 0;
        if answer.accepted {
            if answer.length > self.confirmed {
                // An answer, late maybe: the daemon is there.
                self.waiting = 0;
            }
            self.confirmed = self.confirmed.max(answer.length);
        } else {
            self.sent = answer.length;
            self.confirmed = answer.length;
        }
        self.settle();
    }

    fn settle(&mut self) {
        if self.confirmed >= self.sent {
            self.sent = self.confirmed;
            self.waiting = 0;
        }
    }

    /// A new link opened: what went out on the old one and stayed
    /// unanswered is sent again from the last confirmed length at the next
    /// beat, without waiting out its patience. The daemon's answer (or the
    /// length it says at the opening) puts the Runner where the mirror is.
    pub fn relink(&mut self) {
        self.sent = if self.restart { 0 } else { self.confirmed };
        self.restart_sent = false;
        self.waiting = 0;
        self.unanswered = 0;
    }

    /// Whether the daemon confirmed the first `len` bytes of the file as it
    /// is now: what it held of one replaced since does not count.
    pub fn holds(&self, len: u64) -> bool {
        !self.restart && self.confirmed >= len
    }

    /// What the daemon confirmed of the file.
    pub fn confirmed(&self) -> u64 {
        self.confirmed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: Option<FileIdentity> = Some(FileIdentity {
        device: 1,
        inode: 7,
    });

    /// The next chunk of a file of `len` bytes, sent.
    fn send(c: &mut Cursor, len: u64, max: u64) -> Chunk {
        let chunk = c.next(len, ID, max).expect("something to send");
        c.sent(chunk);
        chunk
    }

    fn answer(length: u64, accepted: bool, restart: bool) -> TranscriptLength {
        TranscriptLength {
            key: AttemptKey::new("r", "n", 1, 1),
            file: "s.jsonl".into(),
            length,
            accepted,
            restart,
        }
    }

    /// CORE-532: a flush out of the beats sends what is new and never
    /// counts toward the patience of what is unconfirmed.
    #[test]
    fn a_send_out_of_the_beats_spends_no_patience() {
        let mut cursor = Cursor::default();
        let chunk = cursor.next_now(10, None, 100).unwrap();
        assert_eq!((chunk.offset, chunk.end), (0, 10));
        cursor.sent(chunk);
        for _ in 0..(MAX_UNCONFIRMED_BEATS * 2) {
            assert_eq!(cursor.next_now(10, None, 100), None);
        }
        let more = cursor.next_now(15, None, 100).unwrap();
        assert_eq!((more.offset, more.end), (10, 15));
        // The beats still resend what stays unconfirmed past their patience.
        cursor.sent(more);
        let resent = (0..=UNCONFIRMED_BEATS).find_map(|_| cursor.next(15, None, 100));
        assert_eq!(resent.map(|c| c.offset), Some(0));
    }

    #[test]
    fn the_mirror_appends_only_a_delta_that_follows_its_length() {
        assert_eq!(MirrorVerdict::rule(10, 10, false), MirrorVerdict::Append);
        assert_eq!(MirrorVerdict::rule(10, 4, false), MirrorVerdict::Refuse);
        assert_eq!(MirrorVerdict::rule(10, 14, false), MirrorVerdict::Refuse);
        assert_eq!(MirrorVerdict::rule(0, 0, false), MirrorVerdict::Append);
    }

    #[test]
    fn a_restart_replaces_the_mirror_from_offset_zero_only() {
        assert_eq!(MirrorVerdict::rule(10, 0, true), MirrorVerdict::Replace);
        assert_eq!(MirrorVerdict::rule(10, 3, true), MirrorVerdict::Refuse);
    }

    #[test]
    fn the_cursor_sends_what_is_new_in_chunks_of_at_most_max() {
        let mut c = Cursor::default();
        assert_eq!(c.next(0, ID, 4), None);
        let first = c.next(10, ID, 4).unwrap();
        assert_eq!((first.offset, first.end, first.restart), (0, 4, false));
        c.sent(first);
        c.told(&answer(4, true, false));
        let second = c.next(10, ID, 4).unwrap();
        assert_eq!((second.offset, second.end), (4, 8));
        c.sent(second);
        c.told(&answer(8, true, false));
        send(&mut c, 10, 4);
        c.told(&answer(10, true, false));
        assert_eq!(c.next(10, ID, 4), None);
        assert_eq!(c.confirmed(), 10);
    }

    #[test]
    fn a_refusal_sends_again_from_the_length_the_daemon_knows() {
        let mut c = Cursor::default();
        send(&mut c, 10, 100);
        // The link dropped it: the next delta is refused with 0.
        let next = c.next(15, ID, 100).unwrap();
        assert_eq!((next.offset, next.end), (10, 15));
        c.sent(next);
        c.told(&answer(0, false, false));
        let again = c.next(15, ID, 100).unwrap();
        assert_eq!((again.offset, again.end), (0, 15));
    }

    #[test]
    fn a_late_acknowledgement_does_not_send_again_what_followed() {
        let mut c = Cursor::default();
        send(&mut c, 10, 100);
        send(&mut c, 20, 100);
        c.told(&answer(10, true, false));
        assert_eq!(c.next(20, ID, 100), None, "10..20 is in flight");
        c.told(&answer(20, true, false));
        assert_eq!(c.next(20, ID, 100), None);
    }

    #[test]
    fn a_delta_never_answered_is_sent_again_after_a_few_beats() {
        let mut c = Cursor::default();
        send(&mut c, 10, 100);
        for _ in 0..UNCONFIRMED_BEATS {
            assert_eq!(c.next(10, ID, 100), None);
        }
        let again = c.next(10, ID, 100).unwrap();
        assert_eq!((again.offset, again.end), (0, 10));
    }

    #[test]
    fn a_truncated_file_is_sent_again_from_its_start_as_a_restart() {
        let mut c = Cursor::default();
        send(&mut c, 10, 100);
        c.told(&answer(10, true, false));
        let restart = c.next(4, ID, 100).unwrap();
        assert_eq!((restart.offset, restart.end, restart.restart), (0, 4, true));
        c.sent(restart);
        // An answer about the file before it was truncated is ignored.
        c.told(&answer(10, false, false));
        c.told(&answer(4, true, true));
        assert_eq!(c.next(4, ID, 100), None);
        let more = c.next(6, ID, 100).unwrap();
        assert_eq!((more.offset, more.end, more.restart), (4, 6, false));
    }

    #[test]
    fn a_file_rewritten_under_the_same_name_is_a_restart_even_when_longer() {
        let mut c = Cursor::default();
        send(&mut c, 10, 100);
        c.told(&answer(10, true, false));
        let other = Some(FileIdentity {
            device: 1,
            inode: 8,
        });
        let restart = c.next(30, other, 100).unwrap();
        assert_eq!(
            (restart.offset, restart.end, restart.restart),
            (0, 30, true)
        );
    }

    #[test]
    fn a_restart_lost_on_the_way_is_sent_again_as_a_restart() {
        let mut c = Cursor::default();
        send(&mut c, 10, 100);
        c.told(&answer(10, true, false));
        send(&mut c, 4, 100);
        for _ in 0..UNCONFIRMED_BEATS {
            assert_eq!(c.next(4, ID, 100), None);
        }
        let again = c.next(4, ID, 100).unwrap();
        assert!(again.restart && again.offset == 0, "{again:?}");
    }

    #[test]
    fn an_empty_rewritten_file_is_still_told_as_a_restart() {
        let mut c = Cursor::default();
        send(&mut c, 10, 100);
        c.told(&answer(10, true, false));
        let restart = c.next(0, ID, 100).unwrap();
        assert_eq!((restart.offset, restart.end, restart.restart), (0, 0, true));
        c.sent(restart);
        assert_eq!(c.next(0, ID, 100), None, "sent once while unanswered");
    }

    #[test]
    fn a_length_beyond_the_file_makes_it_start_again() {
        let mut c = Cursor::default();
        send(&mut c, 5, 100);
        // The mirror holds more than the file: another file once had the name.
        c.told(&answer(50, false, false));
        let restart = c.next(5, ID, 100).unwrap();
        assert!(restart.restart && restart.offset == 0, "{restart:?}");
    }

    #[test]
    fn the_messages_round_trip_and_the_bytes_travel_as_base64() {
        let delta = TranscriptDelta {
            key: AttemptKey::new("r", "n", 1, 1),
            harness: "claude".into(),
            working_dir: "/runner/r/.pdo/runs/r/worktree".into(),
            file: "s.jsonl".into(),
            offset: 3,
            restart: false,
            gzip: b"hi".to_vec(),
            last: false,
        };
        let json = serde_json::to_value(&delta).unwrap();
        assert_eq!(json["gzip"], "aGk=");
        assert!(
            json.get("last").is_none(),
            "an ordinary delta reads as before"
        );
        assert_eq!(
            serde_json::from_value::<TranscriptDelta>(json).unwrap(),
            delta
        );
        let last = TranscriptDelta {
            last: true,
            ..delta
        };
        let json = serde_json::to_value(&last).unwrap();
        assert_eq!(json["last"], true);
        assert_eq!(
            serde_json::from_value::<TranscriptDelta>(json).unwrap(),
            last
        );
        let length: TranscriptLength = serde_json::from_value(serde_json::json!({
            "key": AttemptKey::new("r", "n", 1, 1), "file": "s.jsonl",
            "length": 4, "accepted": true
        }))
        .unwrap();
        assert!(!length.restart);
    }

    #[test]
    fn a_late_answer_while_the_file_grows_sends_nothing_again() {
        let mut c = Cursor::default();
        let mut len = 0;
        for beat in 1..=12u64 {
            len += 10;
            send(&mut c, len, 100);
            // Each answer arrives one beat late: the delta before is told.
            if beat > 1 {
                c.told(&answer(len - 10, true, false));
            }
        }
        assert_eq!(c.sent, 120, "never rewound");
    }

    #[test]
    fn nothing_follows_a_restart_before_the_daemon_took_it() {
        let mut c = Cursor::default();
        send(&mut c, 10, 100);
        c.told(&answer(10, true, false));
        let restart = c.next(8, ID, 4).unwrap();
        assert!(restart.restart && restart.end == 4);
        c.sent(restart);
        assert_eq!(
            c.next(8, ID, 4),
            None,
            "4..8 waits for the restart's answer"
        );
        c.told(&answer(4, true, true));
        let more = c.next(8, ID, 4).unwrap();
        assert_eq!((more.offset, more.end, more.restart), (4, 8, false));
    }

    #[test]
    fn a_daemon_that_never_answers_is_sent_to_less_and_less_often() {
        let mut c = Cursor::default();
        send(&mut c, 10, 100);
        let mut resent_at = Vec::new();
        for beat in 1..=200u32 {
            if let Some(chunk) = c.next(10, ID, 100) {
                c.sent(chunk);
                resent_at.push(beat);
            }
        }
        let gaps: Vec<u32> = resent_at.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(gaps.windows(2).all(|g| g[1] >= g[0]), "{gaps:?}");
        assert!(
            gaps.iter().all(|g| *g <= MAX_UNCONFIRMED_BEATS + 1),
            "{gaps:?}"
        );
        assert!(resent_at.len() < 12, "{resent_at:?}");
    }

    #[test]
    fn a_new_link_sends_again_at_once_from_the_confirmed_length() {
        let mut c = Cursor::default();
        send(&mut c, 10, 100);
        c.told(&answer(10, true, false));
        // Sent on a link that closed, never answered, many times over: the
        // patience grew.
        for _ in 0..5 {
            send(&mut c, 20, 100);
            for _ in 0..=MAX_UNCONFIRMED_BEATS {
                if c.next(20, ID, 100).is_some() {
                    break;
                }
            }
        }
        c.relink();
        let chunk = c.next(20, ID, 100).expect("sent again at once");
        assert_eq!((chunk.offset, chunk.end), (10, 20));
    }

    #[test]
    fn a_new_link_sends_a_restart_again_from_the_start() {
        let mut c = Cursor::default();
        send(&mut c, 10, 100);
        c.told(&answer(10, true, false));
        let restart = send(&mut c, 4, 100);
        assert!(restart.restart);
        assert_eq!(c.next(4, ID, 100), None, "waits for its answer");
        c.relink();
        let again = c.next(4, ID, 100).expect("the restart again");
        assert_eq!((again.offset, again.end, again.restart), (0, 4, true));
    }

    #[test]
    fn the_length_the_daemon_says_at_a_new_link_is_where_the_runner_resumes() {
        let mut c = Cursor::default();
        send(&mut c, 10, 100);
        send(&mut c, 30, 100);
        c.relink();
        // The first delta was applied, its answer lost with the link.
        c.told(&answer(10, false, false));
        let chunk = c.next(30, ID, 100).expect("the rest");
        assert_eq!((chunk.offset, chunk.end), (10, 30));
    }
}
