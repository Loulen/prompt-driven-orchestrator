//! A node of a Run, as the projection folds it.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{CostForm, IterationInfo, NodeStatus};

/// The TypeScript shape of one entry of [`NodeState::frontmatter_violations`]: the
/// payload is copied verbatim from the refusal event, built by the outputs
/// validator as `{ port, field, reason }`.
#[derive(TS)]
#[ts(export, rename = "FrontmatterViolation")]
#[allow(dead_code)]
struct FrontmatterViolationWire {
    port: String,
    field: String,
    reason: String,
}

/// CORE-381: what a NodeRun's agent was frozen on at spawn, and where in the
/// chain `Node → Run → Projet → Acteur → instance → Default` it came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NodeAgent {
    /// The tier that supplied harness, model and effort.
    pub tier: pdo_harness::agent_choice::Tier,
    /// The named profile that tier pointed at; absent for a Custom
    /// combination or a legacy harness-only signal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub profile_id: Option<String>,
    /// The tier gave a Custom combination; neither a profile nor this: a
    /// legacy harness-only signal.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub custom: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub effort: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, rename = "ProjectedNodeState")]
pub struct NodeState {
    pub node_id: String,
    /// #616/ADR-0046: the harness this node's session was **frozen** on at spawn,
    /// read from the `NodeStarted` payload — so the Run view shows, per node, what
    /// actually ran (the run-level default lives on [`RunState::harness`]). `None`
    /// for a node that never opened a `NodeStarted` (a pure skip) or a pre-#616
    /// snapshot; `skip_serializing_if` keeps the wire byte-identical when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub harness: Option<String>,
    /// #653/ADR-0060: the isolation this NodeRun was **frozen** on at spawn,
    /// read from the `NodeStarted` payload. This — not the current document — is
    /// what says where the live iteration works, so editing the graph mid-run
    /// never moves a running node between worktrees. `None` for a node that
    /// never opened a `NodeStarted`, for a structural node, or for a pre-#653
    /// snapshot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub isolated_worktree: Option<bool>,
    /// #669/ADR-0062: the **skills actifs** this NodeRun was frozen with at
    /// spawn (union of the four tiers, each with its origin), read from the
    /// `NodeStarted` payload. `None` for a node that never started, a `script`
    /// node (no agent) or a pre-#669 event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub skills: Option<Vec<pdo_skill::domain::selection::ActiveSkill>>,
    /// #669: selected ids the bank no longer knew at spawn — the node ran
    /// without them (a warning, never a failure). Absent when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing_skills: Vec<pdo_skill::domain::selection::MissingSkill>,
    /// #672: skills promised to this NodeRun that could not be written into its
    /// worktree (versioned homonym, occupied path, content gone) — the node ran
    /// without them. Absent when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped_skills: Vec<pdo_skill::domain::delivery::SkippedSkill>,
    /// CORE-382: the declared variables this NodeRun received at spawn, merged
    /// over the four layers, tokens replaced, each secret without its value
    /// (read from the `NodeStarted` payload). Absent when none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub declared_env: Vec<pdo_workspace::domain::declared_env::ResolvedVar>,
    /// CORE-381: the agentic combination this NodeRun was frozen on at spawn
    /// and the tier of the chain that supplied it (read from the `NodeStarted`
    /// payload). `None` for a node that never started, a `script` node, or a
    /// NodeRun started before the tier was frozen: those read back with their
    /// [`NodeState::harness`] alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub agent: Option<NodeAgent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cost: Option<NodeCost>,
    pub status: NodeStatus,
    pub iter: i64,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
    pub failure_reason: Option<String>,
    /// Why the node was **skipped**: structurally unreachable (#620), or by the
    /// operator, before it started or once stopped or interrupted. Lifted from
    /// the skip event's `reason` payload so it reads at node level and not only
    /// in the log. Present only when `status == Skipped`; a skip is NOT a
    /// failure, so it stays out of `failure_reason` (which the UI paints red).
    /// Absent on every other status — `skip_serializing_if` keeps the wire shape
    /// byte-identical for a non-skipped node.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub skip_reason: Option<String>,
    /// The node was **pruned**: the reachability auto-skip settled it because
    /// the branch feeding it was not taken, and it never ran. A pruned node is
    /// dead for routing (ADR-0082): its edges never fire, the convergence
    /// downstream does not consume it, and an `End` it fed stays unreached.
    ///
    /// Distinct from a skip by the operator (`pdo node skip [--output …]`), which
    /// settles the node as if it had run and keeps feeding downstream: both
    /// project `Skipped`, only the skip event's `source` tells them apart.
    /// Cleared when the node starts (the ▶ of a skipped node). Absent from the
    /// wire when `false`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub pruned: bool,
    #[serde(default)]
    pub iterations: Vec<IterationInfo>,
    #[serde(default)]
    pub frontmatter_retries: i64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Vec<FrontmatterViolationWire>")]
    pub frontmatter_violations: Vec<serde_json::Value>,
    /// #490: declared output ports the validator found empty, from a `script`
    /// node's fail-fast branch (`ValidationError::MissingOutputs`). Mutually
    /// exclusive with `frontmatter_violations` by construction — `ValidationError`
    /// is an exclusive-or, so no discriminator field is needed.
    ///
    /// Without a home, a `script` node that failed on a *missing output* rendered
    /// the red banner with an empty list: the daemon computed the evidence and the
    /// projector threw it away. `skip_serializing_if` mirrors its neighbour, so the
    /// field is **absent** from every pre-#490 response and the wire shape is
    /// byte-identical for any non-`script` failure.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing_outputs: Vec<String>,
    /// #654/ADR-0060: what this NodeRun **delivered** onto the Run's branch — the
    /// two tips its delivery moved the branch between, so `git diff before after`
    /// is exactly its contribution.
    ///
    /// Present for any NodeRun that delivered changes, isolated or not; absent for
    /// one that delivered nothing (no commit was written) and on any pre-#654 log.
    /// It is the presence of *changes*, never the node's type or isolation, that
    /// makes a per-node diff answerable — which is the whole point of recording it
    /// here rather than re-deriving it from a `pdo/sub-*` branch that a
    /// non-isolated NodeRun does not have.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub delivery: Option<NodeDelivery>,
    /// #588 / ADR-0069: why this node is `AwaitingUser` — the declared wait's
    /// cause and message, or the derived « a child run is awaiting you » overlay
    /// ([`crate::domain::child_awaiting`]). Present only while `status == AwaitingUser`;
    /// cleared by `NodeResumed`, `NodeCompletionReleased` and every re-spawn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub awaiting: Option<AwaitingInfo>,
    /// ADR-0133: the node waits **mis de côté**: still `AwaitingUser`, its
    /// session stopped with its Run's place, until the Reprise brings it
    /// back. Absent (`false`) on any other node.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub set_aside: bool,
}

/// The declared wait of a node (#588 / ADR-0069), as the surfaces read it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AwaitingInfo {
    /// `declared` (`pdo wait-user`), `completion_not_released` (a refused
    /// `pdo complete` on an unreleased interactive node), `turn_ended` (the
    /// harness signalled the turn end of an interactive node), `children_pending`
    /// (the orchestrator binding marker, ADR-0064), `child_awaiting` (derived
    /// on read from an awaiting child run, never written to this run's log),
    /// `harness_dialog` (the harness blocks on a dialog only a person may answer, CORE-400) or
    /// `secret_requested` (`pdo secret request`).
    pub cause: String,
    /// The prose the banner shows: the agent's question (capped at
    /// [`pdo_session::domain::declared_wait::MESSAGE_MAX_CHARS`] by the CLI), the daemon's
    /// sentence on a refused completion, or « child run <name> is awaiting you ».
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub message: Option<String>,
    /// When the wait was declared (the event's timestamp) — the banner's
    /// « waiting N min ».
    pub since: String,
    /// The awaiting child run, for the `child_awaiting` overlay only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub child_run_id: Option<String>,
    /// The answers the agent proposes with a `declared` wait (`pdo wait-user
    /// --option`, CORE-367): chips above the Réponse box. Absent when none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub options: Vec<String>,
    /// The user may pick several [`Self::options`], sent together (`--multi`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub multi: bool,
    /// The harness's dialog the node is blocked on, for the `harness_dialog`
    /// cause only (CORE-400): its banner's title and tooltip; `message` is its
    /// text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub dialog: Option<AwaitingDialog>,
    /// The name of the secret its agent requested, for the
    /// `secret_requested` cause only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub secret: Option<String>,
}

impl NodeState {
    /// A node that settled at `lap` without having started.
    pub fn settled(node_id: &str, lap: i64, status: NodeStatus, ts: &str) -> Self {
        Self {
            node_id: node_id.to_string(),
            harness: None,
            isolated_worktree: None,
            skills: None,
            missing_skills: Vec::new(),
            skipped_skills: Vec::new(),
            declared_env: Vec::new(),
            agent: None,
            cost: None,
            status: status.clone(),
            iter: lap,
            started_at: Some(ts.to_string()),
            completed_at: Some(ts.to_string()),
            failure_reason: None,
            skip_reason: None,
            pruned: false,
            iterations: vec![IterationInfo::settled(lap, status, ts)],
            frontmatter_retries: 0,
            frontmatter_violations: Vec::new(),
            missing_outputs: Vec::new(),
            delivery: None,
            awaiting: None,
            set_aside: false,
        }
    }
}

/// A harness's blocking dialog, as the surfaces say it (CORE-400): words of
/// the harness's table of known dialogs, recorded with the wait.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AwaitingDialog {
    /// The dialog's stable id in its harness's table.
    pub id: String,
    /// Who asks (« Claude Code is asking you »).
    pub title: String,
    /// What follows each answer: the banner's tooltip.
    pub hint: String,
    /// The dialog in one clause, after the node's name on the Run's Info tab.
    pub summary: String,
}

/// Cause slugs of [`AwaitingInfo`].
pub const AWAITING_CAUSE_DECLARED: &str = "declared";
pub const AWAITING_CAUSE_COMPLETION_NOT_RELEASED: &str = "completion_not_released";
/// The harness signalled the turn end of an interactive node (CORE-364).
pub const AWAITING_CAUSE_TURN_ENDED: &str = "turn_ended";
pub const AWAITING_CAUSE_CHILD_AWAITING: &str = "child_awaiting";
/// The node's harness shows a dialog only a person may answer (CORE-400).
pub const AWAITING_CAUSE_HARNESS_DIALOG: &str = "harness_dialog";
/// The node's agent requested a Secret confié.
pub const AWAITING_CAUSE_SECRET_REQUESTED: &str =
    pdo_session::domain::secret_request::CAUSE_SECRET_REQUESTED;

/// The `awaiting_reason_code`s of a Run its routing parked
/// ([`super::RunState::is_parked_by_routing`]): no live branch reaches `End`.
pub const PARK_UNROUTED: &str = "unrouted";
/// A bounded region reached `max_iter` with no matching exit edge.
pub const PARK_REGION_EXHAUSTED: &str = "region_exhausted";
/// A bounded region closed by `end_region` with no matching exit edge.
pub const PARK_REGION_ENDED_UNROUTED: &str = "region_ended_unrouted";
/// A bounded region reached its cost cap.
pub const PARK_REGION_BUDGET_EXHAUSTED: &str = "region_budget_exhausted";

/// The `source` of the skip event the reachability sweep appends for a node
/// whose branch was not taken: what makes a [`NodeState::pruned`] node.
pub const AUTO_SKIP_UNREACHABLE_SOURCE: &str = "auto_skip_unreachable";

/// The `source` of the completion `mark_node_done` appends: a person or the
/// Pipeline Manager completes a node in its agent's place.
pub const MARK_NODE_DONE_SOURCE: &str = "mark_node_done";

/// The `source` of the operator's local skip (`skip_node`).
pub const SKIP_NODE_SOURCE: &str = "skip_node";

/// The two Run-branch tips one delivery moved between (#654 / ADR-0060).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NodeDelivery {
    /// The Run branch's tip before the delivery.
    pub before: String,
    /// The Run branch's tip after it. Never equal to `before` — a delivery that
    /// moved nothing records no event at all.
    pub after: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NodeCost {
    pub usd: Option<f64>,
    pub form: Option<CostForm>,
    /// True when every contribution is a reported cost **already in dollars**
    /// (constant 1.0, `pi`): rendered without `~` (#707). See
    /// [`HarnessCost::reported_in_usd`].
    #[serde(default)]
    pub reported_in_usd: bool,
    pub partial: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unpriced_models: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unavailable_reasons: Vec<String>,
    pub executions: i64,
    pub readable_executions: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct StartNodeInfo {
    pub input_path: String,
    pub started_at: String,
    pub target_node_ids: Vec<String>,
    /// Filenames of the images uploaded alongside the text prompt (stored in
    /// `_input/`). Empty when the run was launched without images. Surfaced on
    /// the Start node and in the Start inspector (issue #145).
    #[serde(default)]
    pub input_images: Vec<String>,
    /// Filenames of the NON-image files uploaded alongside the prompt (#779),
    /// also stored in `_input/`. Empty for a run launched without files.
    #[serde(default)]
    pub input_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EndPortStatus {
    pub port_name: String,
    pub status: String,
    pub reason: Option<String>,
    pub fired_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EndNodeInfo {
    pub id: String,
    pub ports: Vec<EndPortStatus>,
}
