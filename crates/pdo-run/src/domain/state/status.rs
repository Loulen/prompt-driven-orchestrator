//! The statuses a Run and its nodes move through.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::AwaitingInfo;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    Running,
    AwaitingUser,
    Completed,
    Failed,
    /// Graceful no-op terminal state (#245): the run fired but had nothing to
    /// do. Terminal and non-`is_live`, distinct from `Completed` (did work) and
    /// `Failed` (genuine error), so "fired but nothing to do" stays honest.
    Skipped,
    Halted,
    Paused,
    Archived,
    /// A **Run en attente** (API 0.46): created, but no Runner that can carry
    /// it has a free place yet. Nothing of it starts (no node, no Pipeline
    /// Manager) until a new Affectation puts it on a Runner, in order of
    /// creation; then it is `Running`. Live: it blocks an overlapping fire,
    /// and stopping it (`cancel_run`) ends it `Halted` without starting
    /// anything.
    WaitingForRunner,
    /// A **Run en préparation** (CORE-441): its Affectation put it on a
    /// provided Runner, and its creation answered at once; that Runner is
    /// getting its workspace (its branch pushed, cloned there, provisioned).
    /// Nothing of it starts (no node, no Pipeline Manager) until the
    /// preparation ends: then it is `Running` (its `RunAssigned`), or
    /// `Failed` with the cause of the clone. Live, as a waiting Run: it
    /// blocks an overlapping fire, and stopping it ends it `Halted` without
    /// starting anything.
    Preparing,
}

impl RunStatus {
    /// The live statuses, those [`is_live`](Self::is_live) accepts: what a
    /// query asks for by name.
    pub const LIVE: [RunStatus; 5] = [
        RunStatus::Running,
        RunStatus::AwaitingUser,
        RunStatus::Paused,
        RunStatus::WaitingForRunner,
        RunStatus::Preparing,
    ];

    /// A Run is "live" while it is `Running`, `AwaitingUser`, `Paused`,
    /// `WaitingForRunner` or `Preparing`. While live, its session-holding nodes still consume
    /// an admission slot and a new trigger fire is blocked by an overlapping
    /// run.
    ///
    /// `Completed`/`Failed`/`Skipped`/`Halted`/`Archived` are terminal: such a
    /// run spawns no new work, so its nodes hold no live session (#215).
    /// `Skipped` is a graceful no-op (#245); `Halted` is terminal-but-resumable
    /// but, while halted, holds nothing either.
    pub fn is_live(&self) -> bool {
        Self::LIVE.contains(self)
    }

    /// Whether nothing of the Run has started yet, and nothing may: it waits
    /// for a Runner, or its Runner is preparing its workspace. No node, no
    /// Pipeline Manager starts before it leaves this state.
    pub fn before_first_node(&self) -> bool {
        matches!(self, RunStatus::WaitingForRunner | RunStatus::Preparing)
    }

    /// A Run is terminal exactly when it is not live — the total complement of
    /// [`is_live`](Self::is_live). `{Completed, Failed, Skipped, Halted,
    /// Archived}`. `Paused` is NOT terminal (it is live: holds a slot, blocks
    /// overlap, is resumable). Defined as `!is_live()` so the two stay mutually
    /// exclusive and exhaustive and a future variant cannot silently fall
    /// between them.
    ///
    /// NOTE: several call sites use a *different* terminality set on purpose
    /// (boot recovery omits `Skipped`; `retry_all` omits `Archived`; the
    /// delete-pipeline guard is a third "active run" predicate). Those are
    /// deliberately NOT migrated onto this method — see the F1/F2/F3 follow-ups
    /// in the #237 plan.
    pub fn is_terminal(&self) -> bool {
        !self.is_live()
    }
}

/// How a Run is isolated — owned by the sandbox context, carried on `RunStarted` and
/// projected into [`RunState::sandbox`].
pub use pdo_sandbox::domain::mode::SandboxMode;

/// Wire tokens of a dropped two-position switch. Don't remove this mapping: `parse`
/// accepts any non-blank token as a profile name, so a historical payload carrying
/// one would project to `Profile("copy")` — an unknown profile — and fail the Run
/// hard. NOT consulted anywhere the user can still type a value: a stored `copy`
/// fails loud at the create chokepoint (ADR-0031 §7).
pub(crate) const LEGACY_SANDBOX_TOKENS: &[&str] = &["copy", "pure"];

/// Visibility of a sandboxed Run's one-time image preparation (#410). Additive to
/// [`RunState`]: `status` is untouched (stays `Running`), so no status consumer is
/// affected. Absent for `off` Runs and for historical/host runs. Projected from the
/// additive [`EventKind::SandboxPrepStarted`]/[`EventKind::SandboxPrepReady`] pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum SandboxPrepState {
    /// The image is being pulled/built and the container has not yet received a session.
    Pending,
    /// The image is ready; the first session is about to spawn (or already has).
    Ready,
    /// The Run ended with its container never up: the preparation failed, or the
    /// Run was stopped meanwhile. Nothing is in progress; a resume or a reopen
    /// prepares it again.
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum NodeStatus {
    Pending,
    /// Throttled by the global session cap: the node is ready to run but no
    /// admission slot is free, so it has *not* spawned a tmux session yet. It
    /// transitions to `Running` once a slot frees (admission control, #159).
    /// An item of a collection says it in its own iteration, its node only when
    /// no item is at work (CORE-675).
    Waiting,
    Running,
    AwaitingUser,
    Completed,
    /// The node was **skipped** and has no result of its own (#620). Either the
    /// resilience sweep pruned it as structurally unreachable (its producing
    /// branch was not taken, so nothing would ever spawn it) rather than let
    /// the run hang, or the operator skipped it (`skip_node`): never started,
    /// stopped or interrupted. **Terminal and satisfied**, exactly like
    /// `Completed` for every scheduling gate (run-completion, re-spawn refusal,
    /// upstream-completion / reachability) — see [`NodeStatus::is_settled_complete`]. It is a distinct
    /// variant ONLY so the UI can grey it out and show *why* it was skipped,
    /// instead of the green "done" cadre a real success wears (a pruned branch
    /// must not read as a branch that ran). It holds no session: a node that never
    /// ran goes through no transient `Running` window. Projected from a
    /// `NodeCompleted` carrying `skipped: true` (`sweep_auto_skips` /
    /// `skip_node`); the skip of a running or a failed node, and the `pdo skip`
    /// of its agent, read `Completed`.
    Skipped,
    Failed,
    Stopped,
    Stale,
    /// The node's session died on an **infra** incident (session death, boot
    /// recovery, spawn-abort) — "la session est morte, pas le travail"
    /// (ADR-0049). **Non terminal** and distinct from `Failed`: the work on
    /// disk is presumed intact, the run parks `AwaitingUser` (never `Failed`),
    /// and a human recovers it (resume-in-worktree or restart-with-artefacts).
    /// Holds no session and cannot progress on its own — a human gesture is
    /// required to reach `Running` again. `Failed` stays reserved for a
    /// deliberate `pdo fail` or a human abandon.
    Interrupted,
}

impl NodeStatus {
    /// Whether a node in this status currently holds a live NodeRun tmux
    /// session, and therefore consumes a global admission slot.
    /// `{Running, AwaitingUser}` (an interactive node keeps its tmux session
    /// attachable indefinitely). EXCLUDES `Waiting`: a throttled node is ready
    /// to run but has *not* spawned a session yet, so it holds no slot (#159).
    /// EXCLUDES `Interrupted`: an infra incident killed the session (ADR-0049),
    /// so a slot it once held is already freed.
    pub fn holds_session(&self) -> bool {
        matches!(self, NodeStatus::Running | NodeStatus::AwaitingUser)
    }

    /// Whether a node in this status can still drive the run forward, so its
    /// presence suppresses a silent-stall verdict (#214).
    /// `{Running, Waiting, AwaitingUser}`. INCLUDES `Waiting` (a throttled node
    /// will spawn and progress as soon as an admission slot frees) — this is
    /// the load-bearing difference from [`holds_session`](Self::holds_session),
    /// which excludes `Waiting`. Collapsing the two would falsely declare a
    /// throttled-but-healthy run stalled (CONTEXT.md, § Réconciliation au
    /// niveau Run). EXCLUDES `Interrupted`: an interrupted node needs a human to
    /// resume/restart it, so it does NOT keep the run schedulable — instead the
    /// run parks `AwaitingUser`, derived in [`finalize`].
    pub fn can_progress(&self) -> bool {
        matches!(
            self,
            NodeStatus::Running | NodeStatus::Waiting | NodeStatus::AwaitingUser
        )
    }

    /// Whether a node in this status was **interrupted by an infra incident**
    /// (ADR-0049) — the one node status that lifts a `Running` run to
    /// `AwaitingUser` with a reason (see [`finalize`]), distinct from the
    /// interactive `AwaitingUser` wait.
    pub fn is_interrupted(&self) -> bool {
        matches!(self, NodeStatus::Interrupted)
    }

    /// Whether this status is a **terminal, satisfied completion** — the node has
    /// discharged its obligation and every scheduling gate should treat it as done:
    /// run-completion (`all_nodes_completed`), re-spawn/reopen refusal
    /// (`transition_guard`), upstream-completion / reachability
    /// (`check_all_upstream_completed`, `edge_is_dead`, loop/collection barriers).
    ///
    /// `{Completed, Skipped}` (#620). A `Skipped` node has no result of its own —
    /// pruned with an empty output, or skipped by the operator — but it is
    /// as *settled* as a `Completed` one and must satisfy the same gates, or the run
    /// would hang waiting on a node that can never spawn. The two differ ONLY in
    /// display (green "done" vs greyed "skipped"); every semantic predicate that
    /// asks "is this node done?" answers yes for both. EXCLUDES the error-ish
    /// terminals (`Failed`/`Stopped`/`Stale`/`Interrupted`), which the
    /// stall / fail-fast / incident paths own.
    pub fn is_settled_complete(&self) -> bool {
        matches!(self, NodeStatus::Completed | NodeStatus::Skipped)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct IterationInfo {
    pub iter: i64,
    pub status: NodeStatus,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub interactive: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub completion_released: bool,
    /// The **closed** Attentes déclarées of this iteration, in milliseconds:
    /// the rule Stats › Performance subtracts (`DeclaredWaitLedger`). A wait
    /// still open is not counted: the node panel adds it from `open_wait_since`.
    /// Absent from the wire when `0`, so an iteration that never waited
    /// serializes byte-identically.
    #[serde(default, skip_serializing_if = "is_zero_ms")]
    pub waited_ms: i64,
    /// When the declared wait still open on this iteration began, by the same
    /// rule: its FIRST marker (a refreshed question is the same wait). Absent
    /// when no declared wait is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_wait_since: Option<String>,
    /// What an item of a collection waits for: its own wait, while its siblings
    /// work or wait beside it (CORE-676). Present only on an item that reads
    /// `AwaitingUser` in a collection still open; the node's own
    /// [`NodeState::awaiting`](super::NodeState::awaiting) says it for any other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub awaiting: Option<AwaitingInfo>,
}

fn is_zero_ms(ms: &i64) -> bool {
    *ms == 0
}
