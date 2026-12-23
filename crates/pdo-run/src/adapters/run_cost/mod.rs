//! Harness-aware USD cost of a Run, derived on read as common contributions.
//! Claude contributions use per-message token `usage` from each parent session
//! transcript plus its subagents. Copilot contributions preserve the reported
//! cumulative cost from its session journal. Unknown harnesses retain their
//! executions and an absence reason without inventing a zero cost.
//!
//! ## Two forms, ventilated by harness (ADR-0052)
//!
//! That transcript-derived path is `claude`'s — a **derived** cost. A second
//! first-party harness, `copilot`, counts its own cost and PDO converts it by a
//! **published constant** ([`pdo_harness::copilot_journal`]) — a **reported** cost, read
//! by session identity, never through the price table (so it can never flag an
//! unpriced model). One attributed fold pairs the two into one summable dollar
//! total that *says* itself per harness (`CostStat::by_harness`): "X via `copilot`,
//! Y via `claude`". A third first-party harness, `pi`, reports a cost **already in
//! dollars** per message (`usage.cost.total`, [`pdo_harness::pi_session`]) — a reported
//! cost of constant 1.0, flagged `reported_in_usd` so the surfaces drop the `~`;
//! a pi message with tokens but no cost makes its node's total unavailable, never
//! `$0` (#707, ADR-0052 §2 amended). A harness with no cost source at all
//! (`opencode`) still makes
//! the whole aggregate "—" with a reason (never `$0`), as before — but only the
//! **total** goes: the per-harness slices are computed and carried alongside the
//! absence, so a Run mixing `opencode` with instrumented harnesses still says where
//! its known dollars came from (#617 FP, ADR-0052 §3).
//!
//! The price table is **injected** by the caller at the request edge. There is
//! deliberately NO N-1-argument wrapper meaning "the embedded prices": the next
//! call site added would silently ignore both disk tiers, uncatchable by test.
//!
//! The `projects_root` is injected by the caller (the #408 observability seam,
//! [`pdo_sandbox::adapters::staging::stores::transcripts_root`]): `~/.claude/projects/` for an
//! `off`/archived run, the staged home while a sandboxed run is live. This
//! module never reads `$HOME` — one root in, path-math + `std::fs` out. The
//! host-home stores of the reported-cost harnesses travel together as a
//! [`HarnessStores`] (`copilot`'s journal store, `pi`'s sessions store).
//!
//! Claude cost is an **estimate, not an invoice**: public list prices, and any
//! model absent from the table contributes $0, flips `partial`, and is named in
//! `unpriced_models`. Derived on read, never persisted (like `LocStat`) — but
//! more durable: archival deletes the run branch (LOC → "—") while leaving
//! `~/.claude/projects/` intact, so an archived run still shows its cost.
//!
//! ## Correctness notes (each verified against real transcripts, ADR-0022)
//! - **Dedup is mandatory.** Claude Code replays assistant messages on
//!   resume/compaction, so the same message is written ~2.3× in a real
//!   transcript. We dedup by `(message.id, requestId)`, keeping the first — the
//!   `usage` is byte-identical within a group, so keep-one is exact (matches
//!   `ccusage`). Without it the number is 2–3× too high.
//! - **Cache tokens don't overlap `input_tokens`.** CC's `input_tokens` excludes
//!   cache tokens, so the four buckets sum without subtraction (matches ccusage).
//! - **Tolerant parsing.** Torn writes (an interleaved-flush `clauclaude-opus-4-8`
//!   was observed) are skipped line-by-line, never `?`-propagated.

mod breakdown;
mod executions;
mod memo;
mod reported;
mod slices;

pub use crate::domain::run_cost::{
    frozen_execution_identity, CostContribution, CostScope, FrozenExecutionIdentity,
    ModelEffortSlice, RunCostBreakdown,
};
pub use breakdown::{compute_run_cost_breakdown, cost_unavailable};
pub use memo::{
    compute_run_cost_breakdown_cached, event_fingerprint, max_transcript_mtime_millis,
    reported_stores_mtime_millis,
};

use crate::domain::prices::PriceTable;
use crate::domain::run_cost::usage::{aggregate_by_model, parse_line, Line, ModelUsage};
use crate::domain::state::{CostForm, CostStat, HarnessCost};
pub use executions::{as_read_from, node_claude_root};
use executions::{
    claude_roots, collect_executions, collect_jsonl_file, collect_jsonl_paths, Execution,
};
use pdo_harness::claude_transcript::cc_project_dirname;
use pdo_runner::application::sandboxes::HarnessStores;
use reported::reported_execution;
use slices::{execution_model_slices, leftover_model_slices, DerivedFold};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::UNIX_EPOCH;

#[cfg(test)]
mod tests;
