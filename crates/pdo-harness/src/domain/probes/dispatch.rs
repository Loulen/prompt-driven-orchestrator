//! The generic consumers' entry points: each capability dispatched to the
//! resolved harness's own implementation ([`resolved`], ADR-0051), never to a
//! parser named by the caller.

use super::{resolved, BackgroundWorkSource, ObservedIdentity};
use crate::domain::background_work::BackgroundWork;

/// `harness`'s context-window peak for this transcript/journal `text`, dispatched
/// to its implementation (ADR-0051 §585) — the seam
/// `stats_performance` calls instead of matching the harness string
/// itself to pick `claude_session_peak` vs `copilot_session_peak`. A harness with
/// no [`HarnessProbes::context_usage_source`] answers `None`.
pub fn context_peak(harness: &str, text: &str) -> Option<u64> {
    resolved(harness).context_peak(text)
}

/// Whether `harness` declares a steering-message source (#792) — the gate
/// `stats_performance` reads before asking for a count, so a harness
/// with none (`opencode`) gets « — » with a reason, never `0`.
pub fn can_count_steering(harness: &str) -> bool {
    resolved(harness).steering_source().is_some()
}

/// `harness`'s steering-message count for one main session's `text`, dispatched
/// to its implementation (ADR-0051, #792). A harness with no
/// [`HarnessProbes::steering_source`] answers `None`.
pub fn steering_count(harness: &str, text: &str) -> Option<u32> {
    resolved(harness).steering_count(text)
}

/// The observed model × effort identities one session file's `text` reports,
/// dispatched to the harness's own reader (ADR-0065 §1, #737) — `claude`'s
/// per-message ids, `pi`'s per-message model + thinking level, `copilot`'s
/// usage-point model + effort. A harness with no
/// [`HarnessProbes::observed_identity_source`] answers an empty `Vec`: the
/// caller falls back to the requested identity, or invents nothing.
pub fn observed_identities(harness: &str, text: &str) -> Vec<ObservedIdentity> {
    resolved(harness).observed_identities(text)
}

/// Whether PDO reads `harness`'s transcript into the Transcript tab.
pub fn can_read_transcript(harness: &str) -> bool {
    resolved(harness).transcript_reading().is_some()
}

/// The normalized records of one line of `harness`'s transcript, dispatched to
/// its reader (ADR-0051). A harness with no reader answers an empty `Vec`.
pub fn transcript_records(
    harness: &str,
    line: &str,
) -> Vec<crate::domain::transcript::TranscriptRecord> {
    resolved(harness).transcript_records(line)
}

/// Whether `harness` constates an end of turn from this transcript `tail`,
/// dispatched to its implementation (ADR-0051). A harness with no substrate
/// answers `false` — never `claude`'s JSONL parser on a foreign store.
pub fn turn_ended(harness: &str, tail: &str) -> bool {
    resolved(harness).classify_turn_ended(tail)
}

/// Whether `harness`'s agent is back at work on a turn, by this transcript
/// `tail`, dispatched to its implementation (CORE-495). A harness with no
/// substrate, or a tail it cannot read, answers `false`.
pub fn turn_resumed(harness: &str, tail: &str) -> bool {
    resolved(harness).classify_turn_resumed(tail)
}

/// Whether the liveness sweep declares the `turn_ended` wait of `harness`'s
/// interactive nodes, no hook reporting their turn end (CORE-498): `copilot`.
pub fn sweep_declares_turn_end_wait(harness: &str) -> bool {
    resolved(harness)
        .turn_end_substrate()
        .is_some_and(|substrate| substrate.sweep_declares_the_wait())
}

/// How `harness` tells that background work is open (CORE-496, ADR-0113);
/// `None` when it writes no such capability: nothing is ever open for it.
pub fn background_work_source(harness: &str) -> Option<BackgroundWorkSource> {
    resolved(harness).background_work_source()
}

/// Whether `harness`'s agent has background work still open at the end of this
/// transcript `text`, whenever it was launched: the pure form of what the
/// daemon reads through
/// [`crate::adapters::background_work_reader::BackgroundWorkReader`].
pub fn background_work_open(harness: &str, text: &str) -> bool {
    BackgroundWork::of(harness, text).open_since(None)
}

/// Whether `harness`'s usage-limit menu is showing in this `pane`, dispatched to
/// its implementation (ADR-0051). A harness with no anchor answers `false`.
pub fn usage_limit_shown(harness: &str, pane: &str) -> bool {
    resolved(harness).detect_usage_limit(pane)
}

/// The hard error `harness`'s transcript `tail` carries, dispatched to its
/// implementation (#615, ADR-0052). A harness whose exit code IS its verdict (or
/// one PDO carries no code for) answers `None`; `copilot` answers with its
/// journal's trailing `session.error`, because it exits 0 on a hard failure.
pub fn hard_error(harness: &str, tail: &str) -> Option<String> {
    resolved(harness).classify_hard_error(tail)
}

/// Whether `harness`'s process exit is a verdict on the turn (ADR-0032) — `true`
/// for `claude`, `false` for `copilot` (which exits 0 on a hard failure, ADR-0052).
/// A death consumer gates its journal read on the negation, so a harness whose
/// death speaks for itself pays no extra I/O.
pub fn exit_code_is_verdict(harness: &str) -> bool {
    resolved(harness).exit_code_is_verdict()
}
