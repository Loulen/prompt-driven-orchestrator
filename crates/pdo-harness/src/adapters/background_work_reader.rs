//! Reading the **background work** a transcript shows open
//! ([`crate::domain::background_work`]) over the whole file, at the cost of what
//! it gained: the one reader behind every decision of ADR-0113 (the wait and
//! the completion at the end of a turn, the set-aside of a Run).

use std::io::{self, ErrorKind};
use std::path::Path;
use std::sync::OnceLock;
use std::time::SystemTime;

use tracing::warn;

use super::file_memo::{FileMemo, FileState};
use crate::domain::background_work::BackgroundWork;
use crate::domain::probes::{background_work_source, BackgroundWorkSource};

/// How many transcripts the daemon's reader keeps: more than the live nodes of
/// a daemon, which every sweep reads, or each would read whole files again. One
/// holds its open work only.
const DAEMON_CAPACITY: usize = 1024;

impl FileState for BackgroundWork {
    fn parsed_to(&self) -> u64 {
        BackgroundWork::parsed_to(self)
    }

    fn feed(&mut self, harness: &str, chunk: &[u8]) {
        BackgroundWork::feed(self, harness, chunk);
    }
}

/// A memo of the background work open in each transcript, keyed by harness and
/// file.
pub struct BackgroundWorkReader {
    memo: FileMemo<BackgroundWork>,
}

impl BackgroundWorkReader {
    pub fn new(capacity: usize) -> Self {
        BackgroundWorkReader {
            memo: FileMemo::new(capacity),
        }
    }

    /// The daemon's reader, shared by the hooks, the commands and the sweep.
    pub fn shared() -> &'static BackgroundWorkReader {
        static READER: OnceLock<BackgroundWorkReader> = OnceLock::new();
        READER.get_or_init(|| BackgroundWorkReader::new(DAEMON_CAPACITY))
    }

    /// Whether `harness`'s transcript at `path` shows background work still
    /// open, launched since `resumed_at` when the session was resumed
    /// ([`BackgroundWork::open_since`]). `false` for a file that is not there:
    /// nothing was launched. An error for one that cannot be read: the caller
    /// says what an unknown fact is worth to it. A harness with nothing to read
    /// costs no read.
    pub fn open(
        &self,
        harness: &str,
        path: &Path,
        resumed_at: Option<SystemTime>,
    ) -> io::Result<bool> {
        if matches!(
            background_work_source(harness),
            None | Some(BackgroundWorkSource::PiSettledTurn)
        ) {
            return Ok(false);
        }
        self.memo
            .read(harness, path, |work| work.open_since(resumed_at))
            .or_else(|e| {
                if e.kind() == ErrorKind::NotFound {
                    return Ok(false);
                }
                warn!("background work not read in {}: {e}", path.display());
                Err(e)
            })
    }

    /// Every byte read from `path` so far for `harness`, or `None` when it was
    /// never read: what a read costs, measured.
    pub fn bytes_read(&self, harness: &str, path: &Path) -> Option<u64> {
        self.memo.bytes_read(harness, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::registry::{CLAUDE, PI};
    use std::io::Write;
    use std::path::PathBuf;

    const LAUNCHED: &str = include_str!("../../tests/fixtures/background_work/bash_launched.jsonl");
    const COMPLETED: &str =
        include_str!("../../tests/fixtures/background_work/bash_completed.jsonl");
    const TURN_ENDED: &str = include_str!("../../tests/fixtures/turn_state/turn_ended.jsonl");

    fn transcript(text: &str) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("transcript.jsonl");
        std::fs::write(&path, text).unwrap();
        (dir, path)
    }

    fn append(path: &Path, text: &str) {
        let mut file = std::fs::OpenOptions::new().append(true).open(path).unwrap();
        file.write_all(text.as_bytes()).unwrap();
    }

    fn read(reader: &BackgroundWorkReader, path: &Path) -> bool {
        reader.open(CLAUDE, path, None).unwrap()
    }

    #[test]
    fn a_transcript_is_read_once_then_only_what_it_gains() {
        let long = format!("{LAUNCHED}{}", TURN_ENDED.repeat(500));
        let (_dir, path) = transcript(&long);
        let reader = BackgroundWorkReader::new(4);
        for _ in 0..3 {
            assert!(read(&reader, &path), "launched far from the end");
        }
        assert_eq!(reader.bytes_read(CLAUDE, &path), Some(long.len() as u64));

        append(&path, COMPLETED);
        assert!(!read(&reader, &path));
        let whole = (long.len() + COMPLETED.len()) as u64;
        assert_eq!(reader.bytes_read(CLAUDE, &path), Some(whole));
    }

    #[test]
    fn a_torn_last_line_is_read_once_complete() {
        let (head, tail) = COMPLETED.split_at(COMPLETED.len() / 2);
        let (_dir, path) = transcript(&format!("{LAUNCHED}{head}"));
        let reader = BackgroundWorkReader::new(4);
        assert!(read(&reader, &path));
        append(&path, tail);
        assert!(!read(&reader, &path));
    }

    #[test]
    fn a_shrunk_a_replaced_and_a_rewritten_file_are_read_afresh() {
        let open = format!("{LAUNCHED}{TURN_ENDED}");
        let reader = BackgroundWorkReader::new(4);

        let (_dir, path) = transcript(&open);
        assert!(read(&reader, &path));
        std::fs::write(&path, TURN_ENDED).unwrap();
        assert!(!read(&reader, &path), "shrunk");

        let (dir, path) = transcript(&open);
        assert!(read(&reader, &path));
        let aside = dir.path().join("aside");
        std::fs::write(&aside, TURN_ENDED.repeat(20)).unwrap();
        std::fs::rename(&aside, &path).unwrap();
        assert!(!read(&reader, &path), "replaced by a longer one");

        let (_dir, path) = transcript(TURN_ENDED);
        assert!(!read(&reader, &path));
        std::fs::write(&path, &open).unwrap();
        assert!(read(&reader, &path), "rewritten in place, longer");
    }

    #[test]
    fn a_missing_file_has_nothing_open() {
        let reader = BackgroundWorkReader::new(4);
        assert!(!read(&reader, Path::new("/nonexistent/transcript.jsonl")));
    }

    /// A folder stands for what opens but does not read.
    #[test]
    fn a_file_that_cannot_be_read_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let reader = BackgroundWorkReader::new(4);
        assert!(reader.open(CLAUDE, dir.path(), None).is_err());
    }

    #[test]
    fn a_harness_with_nothing_to_read_costs_no_read() {
        let (_dir, path) = transcript(LAUNCHED);
        let reader = BackgroundWorkReader::new(4);
        assert!(!reader.open(PI, &path, None).unwrap());
        assert_eq!(reader.bytes_read(PI, &path), None);
    }
}
