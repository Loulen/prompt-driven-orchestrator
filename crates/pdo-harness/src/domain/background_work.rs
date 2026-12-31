//! The **background work** a harness's transcript shows still open (CORE-496,
//! CORE-740, ADR-0113), folded line by line: what the file gained is fed to it,
//! and only the open work is kept, so a launch counts wherever it is in a
//! transcript of any length.
//!
//! What a launch and an end look like is each harness's own
//! ([`super::claude_background`], [`super::copilot_background`]).

use std::time::SystemTime;

use super::probes::{background_work_source, BackgroundWorkSource};
use super::{claude_background, copilot_background};

/// One piece of background work launched and not ended.
#[derive(Debug, Clone, PartialEq, Eq)]
struct OpenWork {
    /// The tool call that launched it.
    call_id: String,
    /// The id the harness gave it, once known.
    work_id: Option<String>,
    /// When the record that launched it was written; `None` when it says no
    /// readable time.
    launched_at: Option<SystemTime>,
}

/// The work still open, in the order of its launches.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct OpenWorks(Vec<OpenWork>);

impl OpenWorks {
    /// Open the work launched by `call_id`, or name it if already open: it
    /// keeps the time of its launch.
    pub(super) fn launch(
        &mut self,
        call_id: &str,
        work_id: Option<String>,
        launched_at: Option<SystemTime>,
    ) {
        match self.0.iter_mut().find(|w| w.call_id == call_id) {
            Some(work) => work.work_id = work_id.or(work.work_id.take()),
            None => self.0.push(OpenWork {
                call_id: call_id.to_string(),
                work_id,
                launched_at,
            }),
        }
    }

    pub(super) fn holds(&self, call_id: &str) -> bool {
        self.0.iter().any(|w| w.call_id == call_id)
    }

    /// End the work named by its tool call id or its own id.
    pub(super) fn end(&mut self, call_id: Option<&str>, work_id: Option<&str>) {
        self.0.retain(|w| {
            let by_call = call_id.is_some_and(|id| id == w.call_id);
            let by_id = work_id.is_some_and(|id| w.work_id.as_deref() == Some(id));
            !(by_call || by_id)
        });
    }
}

/// When `record`, a line of a transcript or a journal, was written.
pub(super) fn launch_time(record: &serde_json::Value) -> Option<SystemTime> {
    pdo_kernel::clock::parse_iso(record["timestamp"].as_str()?)
}

/// The background work one transcript shows open, up to the last complete line
/// fed.
#[derive(Debug, Default)]
pub struct BackgroundWork {
    parsed_to: u64,
    open: OpenWorks,
    copilot_calls: copilot_background::Calls,
}

impl BackgroundWork {
    /// What `text`, a whole transcript of `harness`, shows; its last line
    /// counts even without its line feed.
    pub fn of(harness: &str, text: &str) -> Self {
        let mut work = Self::default();
        if let Some(source) = background_work_source(harness) {
            for line in text.lines() {
                work.read_line(source, line);
            }
        }
        work.parsed_to = text.len() as u64;
        work
    }

    /// The byte offset the next [`Self::feed`] must start at.
    pub fn parsed_to(&self) -> u64 {
        self.parsed_to
    }

    /// Fold `chunk`, the bytes of `harness`'s transcript from
    /// [`Self::parsed_to`] on, complete lines only.
    pub fn feed(&mut self, harness: &str, chunk: &[u8]) {
        let source = background_work_source(harness);
        let complete = chunk
            .iter()
            .rposition(|b| *b == b'\n')
            .map_or(0, |last| last + 1);
        if let Some(source) = source {
            for line in chunk[..complete].split(|b| *b == b'\n') {
                self.read_line(source, &String::from_utf8_lossy(line));
            }
        }
        self.parsed_to += complete as u64;
    }

    fn read_line(&mut self, source: BackgroundWorkSource, line: &str) {
        match source {
            BackgroundWorkSource::ClaudeTaskNotifications => {
                claude_background::read_line(line, &mut self.open);
            }
            BackgroundWorkSource::CopilotJournalNotifications => {
                copilot_background::read_line(line, &mut self.copilot_calls, &mut self.open);
            }
            BackgroundWorkSource::PiSettledTurn => {}
        }
    }

    /// Whether work launched since the session was last resumed is still open;
    /// any open work when it never was (`None`). Work launched before the
    /// resume died with the session that was stopped, and its end may never be
    /// written (ADR-0113 §6). A launch without a readable time counts: an
    /// unknown fact never completes a node at work (ADR-0113 §4).
    pub fn open_since(&self, resumed_at: Option<SystemTime>) -> bool {
        self.open
            .0
            .iter()
            .any(|work| match (work.launched_at, resumed_at) {
                (Some(launched), Some(resumed)) => launched >= resumed,
                _ => true,
            })
    }
}

/// Fed in two reads, cut after each of its lines, `text` leaves the same work
/// open as `whole`, read at once.
#[cfg(test)]
pub(super) fn assert_cuts_change_nothing(harness: &str, text: &str, whole: &BackgroundWork) {
    // `feed` waits for the line feed of the last line, `of` does not.
    let text = format!("{}\n", text.strip_suffix('\n').unwrap_or(text));
    let ends = text.match_indices('\n').map(|(at, _)| at + 1);
    for cut in std::iter::once(0).chain(ends) {
        let mut fed = BackgroundWork::default();
        fed.feed(harness, &text.as_bytes()[..cut]);
        fed.feed(harness, &text.as_bytes()[cut..]);
        assert_eq!(fed.open, whole.open, "{harness}, cut at {cut}");
        assert_eq!(fed.parsed_to(), text.len() as u64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::registry::{CLAUDE, COPILOT, OPENCODE, PI};
    use std::time::Duration;

    const CLAUDE_LAUNCHED: &str =
        include_str!("../../tests/fixtures/background_work/bash_launched.jsonl");
    const COPILOT_AGENT_LAUNCHED: &str =
        include_str!("../../tests/fixtures/background_work/copilot_agent_launched.jsonl");

    fn at(ts: &str) -> SystemTime {
        pdo_kernel::clock::parse_iso(ts).unwrap()
    }

    /// The time of the first record that launches: the call for claude, the
    /// `subagent.started` for a copilot agent.
    #[test]
    fn work_launched_before_the_resume_is_closed_and_any_other_is_open() {
        for (harness, text, launched) in [
            (CLAUDE, CLAUDE_LAUNCHED, at("2026-12-07T11:50:05.491Z")),
            (
                COPILOT,
                COPILOT_AGENT_LAUNCHED,
                at("2026-12-09T10:00:01.200Z"),
            ),
        ] {
            let work = BackgroundWork::of(harness, text);
            let ms = Duration::from_millis(1);
            assert!(!work.open_since(Some(launched + ms)), "{harness}: before");
            assert!(work.open_since(Some(launched)), "{harness}: at");
            assert!(work.open_since(Some(launched - ms)), "{harness}: after");
            assert!(work.open_since(None), "{harness}: never resumed");
        }
    }

    #[test]
    fn a_launch_without_a_readable_time_counts_as_open() {
        for text in [
            CLAUDE_LAUNCHED.replace("\"timestamp\"", "\"at\""),
            CLAUDE_LAUNCHED.replace("2026-12-07T", "the 7th, "),
        ] {
            let work = BackgroundWork::of(CLAUDE, &text);
            assert!(work.open_since(Some(at("2099-01-01T00:00:00Z"))));
        }
    }

    /// The resume closes what it killed, not what the resumed agent launched.
    #[test]
    fn work_launched_since_the_resume_is_open_beside_older_work() {
        let since = CLAUDE_LAUNCHED
            .replace("toolu_013KkJt8ek7Hyy4YnXuEaRxs", "toolu_since")
            .replace("2026-12-07T11:50", "2026-12-07T12:50");
        let work = BackgroundWork::of(CLAUDE, &format!("{CLAUDE_LAUNCHED}{since}"));
        assert!(work.open_since(Some(at("2026-12-07T12:00:00Z"))));
        assert!(!work.open_since(Some(at("2026-12-07T13:00:00Z"))));
    }

    #[test]
    fn a_torn_line_waits_for_its_end() {
        let bytes = CLAUDE_LAUNCHED.as_bytes();
        let first_line = CLAUDE_LAUNCHED.find('\n').unwrap() + 1;
        let mut work = BackgroundWork::default();
        work.feed(CLAUDE, &bytes[..first_line - 1]);
        assert_eq!(work.parsed_to(), 0);
        assert!(!work.open_since(None));
        work.feed(CLAUDE, &bytes[..first_line]);
        assert_eq!(work.parsed_to(), first_line as u64);
        assert!(work.open_since(None));
    }

    #[test]
    fn a_harness_with_nothing_to_read_has_nothing_open() {
        for harness in [PI, OPENCODE] {
            let mut work = BackgroundWork::default();
            work.feed(harness, CLAUDE_LAUNCHED.as_bytes());
            assert!(!work.open_since(None), "{harness}");
            assert_eq!(work.parsed_to(), CLAUDE_LAUNCHED.len() as u64);
        }
    }
}
