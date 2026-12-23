//! Liveness sweep policy for the nodes of a live Run.
//!
//! **Session death is the only verdict of death (#469, ADR-0032).** For an agent
//! node the death of the agent *is* the death of the tmux session by
//! construction: `pdo_session::domain::launch::wrap_with_env` emits the bash
//! script `<exports> && <tail>` the session runs and `build_agent_tail` emits
//! `exec claude …`, so the `claude` process **is** the pane leader of the
//! session's only window. It exits → the pane dies → the session dies →
//! `session_alive == false`. Same in a sandbox: the pane carries the
//! `docker exec` client, which returns as soon as claude exits inside the
//! container. `remain-on-exit` is never armed.
//!
//! That fact is why there is no idle threshold here any more. A transcript-mtime
//! proxy adds nothing to death detection — what it catches *beyond*
//! [`Detection::SessionDied`] is exclusively the agent that is **alive but
//! silent**, i.e. "wedged" or "not progressing", and a `docker build` or a
//! `cargo test --workspace` is indistinguishable from either. Measured on a real
//! 679-record transcript of a healthy node: five silent gaps of 155 s, 185 s,
//! 214 s, 270 s and 291 s. The old 120 s threshold was not mis-calibrated, it was
//! structurally incapable, and one false positive cost a whole Run.
//!
//! What the sweep still does, beyond death:
//! - **usage-limit menu** (#290): observability only, the node stays `Running`;
//! - **turn-end auto-completion** (#469 §2): opt-in, and keyed on a *constated
//!   end of turn* ([`parse_turn_state`]) — never on a duration.

use crate::domain::event;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::time::{Duration, SystemTime};

use crate::domain::event::EventKind;

use crate::application::node::outputs as outputs_validator;
use pdo_pipeline::domain::pipeline;

pub use super::assess::*;
pub use super::diagnostics::*;

/// How often the background sweep wakes up. Surfaced by `GET /stale/health`
/// (#251) and mirrors `trigger_scheduler::TICK_INTERVAL_SECS`.
///
/// Since #469 this is the sweep's *only* time constant on the liveness path:
/// there is no idle age that "counts as stale" for it to be compared against.
pub const STALE_TICK_INTERVAL_SECS: u64 = 30;

/// How many trailing bytes of a node's Claude Code transcript the turn-end probe
/// reads (#469 §2). Never the whole file: a long node's `.jsonl` runs to
/// megabytes and the sweep visits every live node every
/// [`STALE_TICK_INTERVAL_SECS`].
///
/// A window that clips mid-record is a *designed-for* case, not a bug:
/// [`parse_turn_state`] skips every unparseable line and answers
/// [`TurnState::Unknown`] when nothing substantial survives — and `Unknown`
/// behaves as "at work", so a clipped read can only ever be conservative.
pub const TRANSCRIPT_TAIL_BYTES: u64 = 256 * 1024;

/// Anti-bounce window before a constated end of turn may be acted on (#469 §2).
///
/// The transcript mtime survives the removal of the idle threshold in **this one
/// role and no other**: it is not an oracle for "is the agent alive", it only
/// keeps the sweep from racing a write still in flight (a final `assistant`
/// record whose successor is being appended as we read). A clock-skewed *future*
/// mtime counts as not-quiet — conservative by construction.
pub const TURN_END_QUIET_PERIOD: Duration = Duration::from_secs(60);

/// Env seam for the turn-end auto-completion setting (#469 §4, ADR-0015).
/// Middle tier of `stored → env → default(false)`; the resolver is
/// [`autocomplete_turn_end_with`].
pub const AUTOCOMPLETE_TURN_END_ENV: &str = "PDO_AUTOCOMPLETE_TURN_END";

/// Built-in default for turn-end auto-completion: **off**.
///
/// Load-bearing (ADR-0012, autonomy is earned): a terminal action the runtime
/// initiates on its own must be opted into. With it off, the sweep performs
/// exactly one `session_exists` per live node and reads no transcript at all —
/// strictly cheaper than the pre-#469 path, which paid a `read_dir` plus an
/// outputs validation per node per tick.
pub const AUTOCOMPLETE_TURN_END_DEFAULT: bool = false;

/// Parse a stored/env boolean flag. `None` for anything unrecognised, so a typo
/// falls through to the next precedence tier instead of silently meaning `false`.
pub fn parse_bool_setting(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

/// The `env` tier of the turn-end auto-completion setting (#469 §4).
pub fn env_autocomplete_turn_end() -> Option<bool> {
    std::env::var(AUTOCOMPLETE_TURN_END_ENV)
        .ok()
        .as_deref()
        .and_then(parse_bool_setting)
}

/// Resolve turn-end auto-completion: `stored → env → default(false)` (#469 §4,
/// ADR-0015).
///
/// `stored` is the raw `instance_config.autocomplete_turn_end` column: `Some(0)`
/// is a stored **off** and wins over the env, exactly like a stored `0` would for
/// any other knob; only SQL `NULL` (`None`) falls through.
pub fn autocomplete_turn_end_with(stored: Option<i64>) -> bool {
    match stored {
        Some(v) => v != 0,
        None => env_autocomplete_turn_end().unwrap_or(AUTOCOMPLETE_TURN_END_DEFAULT),
    }
}

/// What the sweep concluded about one live node.
///
/// There is deliberately **no `Stale` variant** (#469, ADR-0032): a verdict that
/// meant "alive but idle past N seconds" produced false positives that were
/// terminal *and* irrecoverable — the node latched out of the probe set, its
/// later `node_done` was refused by the completion guard, and
/// `reconcile_run_level_stall` failed the whole Run within the same sweep. The
/// `NodeStale` **event** and `NodeStatus::Stale` survive for historical Runs (the
/// log is append-only), but nothing in the daemon emits them any more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Detection {
    /// The node's tmux session is gone. The **only** verdict of death.
    SessionDied,
    /// The agent is alive and has visibly finished its turn with valid outputs,
    /// and turn-end auto-completion is enabled (#469 §2). Produced by
    /// [`assess_node`], never by [`decide`]: it needs two probes past liveness.
    TurnEnded,
    /// Nothing to do. Includes every "alive but not progressing" shape —
    /// mid-tool-call, wedged on an interactive prompt, API retries exhausted.
    Ok,
}

/// Pure liveness decision: session alive or not (#469 §1).
///
/// This *is* the whole of it now. `session_alive == false` is the single
/// authority on death (see the module docs for why the double `exec` makes the
/// agent's exit and the session's death the same event); everything else the
/// sweep does hangs off [`Detection::Ok`] in [`assess_node`].
pub fn decide(session_alive: bool) -> Detection {
    if session_alive {
        Detection::Ok
    } else {
        Detection::SessionDied
    }
}

/// Whether the transcript has been quiet long enough for a constated end of turn
/// to be acted on (#469 §2 anti-bounce). See [`TURN_END_QUIET_PERIOD`] for why
/// the mtime survives *only* in this role.
pub(super) fn quiet_long_enough(mtime: SystemTime, now: SystemTime) -> bool {
    now.duration_since(mtime).unwrap_or(Duration::ZERO) >= TURN_END_QUIET_PERIOD
}

/// The trailing slice of a node's transcript plus the mtime of that same file
/// (#469 §2).
///
/// One probe returning both, deliberately: the anti-bounce
/// ([`TURN_END_QUIET_PERIOD`]) must be evaluated against the *file we just
/// tailed*. A second `jsonl_mtime()` probe could resolve a different newest
/// `.jsonl` between the two calls and let a stale quiet-check greenlight a fresh
/// tail. It is also what makes "setting off ⇒ zero transcript I/O" provable: one
/// method, never called.
#[derive(Debug, Clone)]
pub struct TranscriptTail {
    /// Last [`TRANSCRIPT_TAIL_BYTES`] bytes, lossily decoded. May begin
    /// mid-record — [`parse_turn_state`] is built for that.
    pub text: String,
    /// mtime of the tailed file. The anti-bounce clock, **not** an activity
    /// oracle: Claude Code writes untimestamped metadata records that bump it
    /// without any agent activity behind them.
    pub mtime: SystemTime,
}

/// Read the last [`TRANSCRIPT_TAIL_BYTES`] of `path` together with its mtime.
///
/// `None` on any I/O failure (absent file, unreadable) — which
/// [`assess_node`] treats as "no signal", i.e. leave the node alone. Seeks rather
/// than reading the file whole, so a multi-megabyte transcript costs one
/// bounded read per live node per sweep.
pub fn read_transcript_tail(path: &Path) -> Option<TranscriptTail> {
    let mut file = std::fs::File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    let mtime = meta.modified().ok()?;
    let len = meta.len();
    let start = len.saturating_sub(TRANSCRIPT_TAIL_BYTES);
    if start > 0 {
        file.seek(SeekFrom::Start(start)).ok()?;
    }
    let mut buf = Vec::with_capacity((len - start) as usize);
    file.take(TRANSCRIPT_TAIL_BYTES)
        .read_to_end(&mut buf)
        .ok()?;
    Some(TranscriptTail {
        // Lossy: the seek can land mid-codepoint, and a replacement char only
        // ever breaks the JSON of the leading partial record, which is skipped.
        text: String::from_utf8_lossy(&buf).into_owned(),
        mtime,
    })
}

/// Validate outputs for a node using the pipeline definition.
///
/// Since #469 this is consulted **only** behind a constated
/// [`TurnState::TurnEnded`] — never behind a duration. It is the second of the
/// two independent guards on auto-completion: it is what stops an agent that
/// ended its turn to *ask a question* from being completed, since its outputs
/// are still incomplete.
pub fn validate_outputs(
    pipeline_path: &Path,
    node_id: &str,
    iter: i64,
    artifacts_dir: &Path,
) -> bool {
    let yaml = match std::fs::read_to_string(pipeline_path) {
        Ok(y) => y,
        Err(_) => return false,
    };
    let pipeline_def = match pipeline::parse_pipeline(&yaml) {
        Ok(p) => p.pipeline,
        Err(_) => return false,
    };

    outputs_validator::validate(&pipeline_def, node_id, iter, artifacts_dir).is_ok()
}

/// Build events for a detection result.
///
/// Only [`Detection::SessionDied`] has an event of its own here.
/// [`Detection::TurnEnded`] deliberately produces **none** (#469 §3): appending a
/// `NodeAutoCompleted` straight into the log was the defect of the old design —
/// on an isolated node it would record a `Completed` whose commit
/// stayed on the `pdo/sub-…` branch, with the downstream receiving nothing. Its
/// terminal event is appended by the *shared node-completion body*, past the
/// forgotten-run refusal, the completion guard and
/// `commit_and_merge_sub_worktree_inner`.
pub fn detection_events(
    detection: &Detection,
    run_id: &str,
    node_id: &str,
    iter: i64,
) -> Vec<event::Event> {
    // The session-died cause names the dead tmux session (#213 AC1) so the
    // incident is self-explanatory in the UI/log. Since résilience (ADR-0049)
    // this is a `NodeInterrupted`, not a `NodeFailed`: "la session est morte,
    // pas le travail" — the run parks `AwaitingUser` (derived in `finalize`),
    // never `Failed`, and a human resumes or restarts it.
    let (kind, reason) = match detection {
        Detection::Ok | Detection::TurnEnded => return vec![],
        Detection::SessionDied => {
            let session = pdo_session::domain::names::node_session_name(run_id, node_id, iter);
            (
                EventKind::NodeInterrupted,
                format!("session_died: tmux session {session} no longer exists"),
            )
        }
    };

    vec![event::Event {
        id: None,
        run_id: run_id.to_string(),
        ts: pdo_kernel::clock::now_iso(),
        kind,
        node_id: Some(node_id.to_string()),
        iter: Some(iter),
        payload: Some(serde_json::json!({ "reason": reason })),
    }]
}
