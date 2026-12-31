//! Reading a transcript file into its normalized index
//! ([`crate::domain::transcript`]), once.
//!
//! The reader keeps one [`TranscriptIndex`] per file ([`FileMemo`]: only the
//! bytes a file gained are read again). Turning pages, polling a live session
//! or opening a tool call never re-reads the whole file: a page is cut from the
//! index in memory, and a tool call's detail reads back its two lines by their
//! byte spans.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::OnceLock;

use super::file_memo::{FileMemo, FileState};
use crate::domain::probes;
use crate::domain::transcript::{
    tool_detail, IndexSearch, Needle, Span, ToolCallDetail, TranscriptIndex, TranscriptPage,
};

/// How many transcripts the daemon's reader keeps indexed: enough for every
/// node iteration of a large Run, so a search over the whole Run reads each
/// file once, then only what it gains.
const DAEMON_CAPACITY: usize = 64;

impl FileState for TranscriptIndex {
    fn parsed_to(&self) -> u64 {
        TranscriptIndex::parsed_to(self)
    }

    fn feed(&mut self, harness: &str, chunk: &[u8]) {
        TranscriptIndex::feed(self, chunk, |line| {
            probes::transcript_records(harness, line)
        });
    }
}

/// A memo of transcript indexes, keyed by harness and file.
pub struct TranscriptReader {
    memo: FileMemo<TranscriptIndex>,
}

impl TranscriptReader {
    pub fn new(capacity: usize) -> Self {
        TranscriptReader {
            memo: FileMemo::new(capacity),
        }
    }

    /// The daemon's reader, shared by every request.
    pub fn shared() -> &'static TranscriptReader {
        static READER: OnceLock<TranscriptReader> = OnceLock::new();
        READER.get_or_init(|| TranscriptReader::new(DAEMON_CAPACITY))
    }

    /// The page of at most `limit` entries from `after` on, after indexing
    /// what the file gained since the last read.
    pub fn page(
        &self,
        harness: &str,
        path: &Path,
        after: usize,
        limit: usize,
    ) -> io::Result<TranscriptPage> {
        self.with_index(harness, path, |index| {
            index.page(Some(harness.to_string()), after, limit)
        })
    }

    /// The detail of the tool call at `index`, read back from its two lines;
    /// `None` when that entry is not a tool call.
    pub fn tool_detail(
        &self,
        harness: &str,
        path: &Path,
        index: usize,
    ) -> io::Result<Option<ToolCallDetail>> {
        let Some(spans) = self.with_index(harness, path, |i| i.tool_spans(index))? else {
            return Ok(None);
        };
        let mut file = File::open(path)?;
        let call = read_span(&mut file, spans.call)?;
        let result = spans
            .result
            .map(|span| read_span(&mut file, span))
            .transpose()?;
        let read = spans.call.len + spans.result.map_or(0, |s| s.len);
        self.memo.count_read(harness, path, read);
        Ok(tool_detail(
            &spans.call_id,
            &call,
            result.as_deref(),
            |line| probes::transcript_records(harness, line),
        ))
    }

    /// The entries of the file holding `needle`, after indexing what the file
    /// gained since the last read: every one counted, the first `keep` with
    /// their excerpt. `cancelled` stops it between entries.
    ///
    /// A search never evicts a memoized index: past the memo's capacity, a file
    /// not memoized yet is indexed for this search only.
    pub fn search(
        &self,
        harness: &str,
        path: &Path,
        needle: &Needle,
        keep: usize,
        cancelled: &dyn Fn() -> bool,
    ) -> io::Result<IndexSearch> {
        self.memo
            .read_without_evicting(harness, path, |index| index.search(needle, keep, cancelled))
    }

    /// Run `f` on the file's index, brought up to date first — the seam every
    /// reader of a normalized transcript goes through (a page, a search).
    pub fn with_index<R>(
        &self,
        harness: &str,
        path: &Path,
        f: impl FnOnce(&TranscriptIndex) -> R,
    ) -> io::Result<R> {
        self.memo.read(harness, path, f)
    }

    /// Every byte read from `path` so far for `harness`, or `None` when it is
    /// not indexed: what a read costs, measured.
    pub fn bytes_read(&self, harness: &str, path: &Path) -> Option<u64> {
        self.memo.bytes_read(harness, path)
    }
}

fn read_span(file: &mut File, span: Span) -> io::Result<String> {
    file.seek(SeekFrom::Start(span.offset))?;
    let mut bytes = Vec::with_capacity(span.len as usize);
    file.take(span.len).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::registry::{CLAUDE, PI};
    use crate::domain::transcript::TranscriptEntry;
    use std::io::Write;
    use std::path::PathBuf;

    const PI_FIXTURE: &str = include_str!("../../tests/fixtures/transcript/pi.jsonl");

    fn claude_line(i: usize) -> String {
        if i.is_multiple_of(2) {
            serde_json::json!({
                "type": "assistant", "uuid": format!("a{i}"), "timestamp": "2026-10-19T10:00:00Z",
                "message": {"role": "assistant", "content": [
                    {"type": "thinking", "thinking": "x".repeat(400)},
                    {"type": "tool_use", "id": format!("t{i}"), "name": "Bash", "input": {"command": format!("echo {i}")}}
                ]}
            })
        } else {
            serde_json::json!({
                "type": "user", "uuid": format!("u{i}"),
                "message": {"role": "user", "content": [
                    {"type": "tool_result", "tool_use_id": format!("t{}", i - 1), "content": "y".repeat(800)}
                ]}
            })
        }
        .to_string()
    }

    fn long_transcript(lines: usize) -> String {
        let mut text = String::new();
        for i in 0..lines {
            text.push_str(&claude_line(i));
            text.push('\n');
        }
        text
    }

    /// The cost criterion, measured on a long transcript: opening the tab and
    /// turning every page reads the file once; a live append reads only what
    /// was appended; a tool detail reads its two lines.
    #[test]
    fn pages_of_a_long_transcript_read_the_file_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("long.jsonl");
        let text = long_transcript(6_000);
        std::fs::write(&path, &text).unwrap();
        let reader = TranscriptReader::new(4);

        let started = std::time::Instant::now();
        let first = reader.page(CLAUDE, &path, 0, 50).unwrap();
        let first_read = started.elapsed();
        assert_eq!(first.total, 3_000);
        assert_eq!(first.entries.len(), 50);
        assert_eq!(reader.bytes_read(CLAUDE, &path), Some(text.len() as u64));

        let started = std::time::Instant::now();
        let mut after = first.next;
        let mut pages = 1;
        while let Some(from) = after {
            let page = reader.page(CLAUDE, &path, from as usize, 50).unwrap();
            after = page.next;
            pages += 1;
        }
        let other_pages = started.elapsed();
        assert_eq!(pages, 60);
        assert_eq!(
            reader.bytes_read(CLAUDE, &path),
            Some(text.len() as u64),
            "turning 59 more pages read nothing more from the file"
        );
        eprintln!(
            "{} bytes: first page {first_read:?}, the 59 others {other_pages:?}",
            text.len()
        );

        let mut appended = String::new();
        for i in 6_000..6_002 {
            appended.push_str(&claude_line(i));
            appended.push('\n');
        }
        std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(appended.as_bytes())
            .unwrap();
        let live = reader.page(CLAUDE, &path, 3_000, 50).unwrap();
        assert_eq!(live.total, 3_001);
        assert_eq!(live.entries.len(), 1);
        assert_eq!(
            reader.bytes_read(CLAUDE, &path),
            Some((text.len() + appended.len()) as u64),
            "a live poll reads only the appended bytes"
        );

        let before = reader.bytes_read(CLAUDE, &path).unwrap();
        let detail = reader.tool_detail(CLAUDE, &path, 7).unwrap().unwrap();
        assert_eq!(detail.output.as_deref(), Some("y".repeat(800).as_str()));
        let spent = reader.bytes_read(CLAUDE, &path).unwrap() - before;
        assert!(
            spent < 2_000,
            "a tool detail reads its two lines, not the file ({spent})"
        );
    }

    /// A search reads the file once; searching again, as one types, reads
    /// only what the file gained.
    #[test]
    fn a_search_reads_the_file_once_then_what_it_gains() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("long.jsonl");
        let text = long_transcript(2_000);
        std::fs::write(&path, &text).unwrap();
        let reader = TranscriptReader::new(4);
        let never = || false;

        let found = reader
            .search(CLAUDE, &path, &Needle::new("ECHO 1").unwrap(), 5, &never)
            .unwrap();
        // The even commands from 10 on that start with a 1: 1x, 1xx, 1xxx.
        assert_eq!(found.matched, 5 + 50 + 500);
        assert_eq!(found.hits.len(), 5);
        assert_eq!(reader.bytes_read(CLAUDE, &path), Some(text.len() as u64));

        let again = reader
            .search(CLAUDE, &path, &Needle::new("echo 12").unwrap(), 5, &never)
            .unwrap();
        assert_eq!(again.matched, 1 + 5 + 50);
        assert_eq!(
            reader.bytes_read(CLAUDE, &path),
            Some(text.len() as u64),
            "a second search read nothing more"
        );
    }

    #[test]
    fn a_torn_tail_is_indexed_once_the_line_is_complete() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pi.jsonl");
        let (head, tail) = PI_FIXTURE.split_at(PI_FIXTURE.len() - 30);
        std::fs::write(&path, head).unwrap();
        let reader = TranscriptReader::new(4);
        let partial = reader.page(PI, &path, 0, 100).unwrap();
        assert_eq!(partial.total, 4);
        std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(tail.as_bytes())
            .unwrap();
        let whole = reader.page(PI, &path, 0, 100).unwrap();
        assert_eq!(whole.total, 5);
        assert!(matches!(
            whole.entries.last(),
            Some(TranscriptEntry::Message { text, .. }) if text == "Only to typing."
        ));
    }

    #[test]
    fn a_rewritten_file_is_indexed_afresh() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pi.jsonl");
        std::fs::write(&path, PI_FIXTURE).unwrap();
        let reader = TranscriptReader::new(4);
        assert_eq!(reader.page(PI, &path, 0, 100).unwrap().total, 5);
        let first_line = PI_FIXTURE.lines().take(3).collect::<Vec<_>>().join("\n") + "\n";
        std::fs::write(&path, first_line).unwrap();
        assert_eq!(reader.page(PI, &path, 0, 100).unwrap().total, 1);
    }

    #[test]
    fn a_missing_file_is_an_error_the_caller_reads_as_empty() {
        let reader = TranscriptReader::new(4);
        let err = reader
            .page(PI, Path::new("/nonexistent/pdo/transcript.jsonl"), 0, 10)
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn a_search_past_the_memo_s_capacity_evicts_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let reader = TranscriptReader::new(1);
        let viewed = dir.path().join("viewed.jsonl");
        let other = dir.path().join("other.jsonl");
        std::fs::write(&viewed, PI_FIXTURE).unwrap();
        std::fs::write(&other, PI_FIXTURE).unwrap();
        reader.page(PI, &viewed, 0, 1).unwrap();
        let found = reader
            .search(PI, &other, &Needle::new("typing").unwrap(), 10, &|| false)
            .unwrap();
        assert_eq!(found.matched, 1, "the file is searched all the same");
        assert!(
            reader.bytes_read(PI, &viewed).is_some(),
            "the viewed transcript stays"
        );
        assert!(reader.bytes_read(PI, &other).is_none());
    }

    #[test]
    fn the_memo_drops_the_least_recently_read_file() {
        let dir = tempfile::tempdir().unwrap();
        let reader = TranscriptReader::new(2);
        let paths: Vec<PathBuf> = (0..3)
            .map(|i| {
                let path = dir.path().join(format!("{i}.jsonl"));
                std::fs::write(&path, PI_FIXTURE).unwrap();
                path
            })
            .collect();
        reader.page(PI, &paths[0], 0, 1).unwrap();
        reader.page(PI, &paths[1], 0, 1).unwrap();
        reader.page(PI, &paths[0], 0, 1).unwrap();
        reader.page(PI, &paths[2], 0, 1).unwrap();
        assert!(reader.bytes_read(PI, &paths[0]).is_some());
        assert!(reader.bytes_read(PI, &paths[1]).is_none());
        assert!(reader.bytes_read(PI, &paths[2]).is_some());
    }
}
