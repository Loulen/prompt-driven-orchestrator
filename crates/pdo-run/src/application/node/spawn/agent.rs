//! The agent of a NodeRun, whoever starts it: the scheduler, a relaunch, or
//! the Start button. Its combination, its harness and its skills are resolved
//! here once for all of them, and frozen on `NodeStarted` from the same value.

use pdo_harness::agent_choice::{Resolved, Via};
use pdo_harness::registry::HarnessDescriptor;
use pdo_runner::domain::contract::NodeTail;
use pdo_skill::domain::delivery::SkippedSkill;
use pdo_skill::domain::selection::ResolvedSkills;

pub use super::harness::HarnessRefusal;
use super::*;
use crate::domain::event;
use crate::domain::state::RunState;

/// The log of a Run and its projection, as one read of it gave them.
pub type RunLog<'a> = (&'a [event::Event], &'a RunState);

/// What the session of an agent node runs. A `script` node has none: it
/// launches no agent (ADR-0017).
#[derive(Debug, Clone)]
pub struct NodeAgent {
    /// The harness, the model and the effort, with the tier that supplied them
    /// (CORE-381). Resolved values, never the raw `NodeDef`'s (#347, #424).
    pub resolved: Resolved,
    pub descriptor: HarnessDescriptor,
    /// The env of the harness's staging set, in a sandboxed Run (#708).
    pub set_env: Vec<(String, String)>,
    /// The skills actifs (ADR-0062).
    pub skills: ResolvedSkills,
    /// #473/#550: pinned only for a harness that can honour it (`claude`); one
    /// that cannot (`opencode`: a fresh id errors) is attributed by working
    /// dir. A fresh id per spawn: a `restart_node` of the same iteration gets
    /// its own transcript.
    pub session_id: Option<String>,
}

/// The agent `node` launches on in `run` (its log and its projection), `None`
/// for a `script` node; why it cannot launch otherwise. Nothing is recorded in
/// the log: the caller says the refusal its own way.
pub async fn resolve(
    deps: SpawnDeps<'_>,
    spawn_ctx: &SpawnContext<'_>,
    node: &pipeline::NodeDef,
    run: Option<RunLog<'_>>,
) -> Result<Option<NodeAgent>, HarnessRefusal> {
    let Some(resolved) = resolve::harness(deps, spawn_ctx, node, run).await else {
        return Ok(None);
    };
    let skills = resolve::skills(deps, spawn_ctx, node, run)
        .await
        .unwrap_or_default();
    let sandboxed = run.is_some_and(|(_, run)| !run.sandbox.is_off());
    let (descriptor, set_env) =
        harness::prepare(deps, spawn_ctx, node, &resolved.combo.harness, sandboxed).await?;
    let session_id = descriptor
        .pins_session_id()
        .then(|| uuid::Uuid::new_v4().to_string());
    Ok(Some(NodeAgent {
        resolved,
        descriptor,
        set_env,
        skills,
        session_id,
    }))
}

impl NodeAgent {
    pub fn harness(&self) -> &str {
        &self.resolved.combo.harness
    }

    /// The tail of its session.
    pub fn tail(&self) -> NodeTail {
        NodeTail::Agent {
            harness: Box::new(self.descriptor.clone()),
            model: self.resolved.combo.model.clone(),
            effort: self.resolved.combo.effort.clone(),
            session_id: self.session_id.clone(),
        }
    }

    /// The ids of its skills, for the Commande de nœud.
    pub fn skill_ids(&self) -> Vec<String> {
        self.skills.skills.iter().map(|s| s.id.clone()).collect()
    }
}

/// FREEZE `agent` on the `NodeStarted` of its launch (ADR-0007): the resume
/// path, the sweep and the inspector read what was launched there, never what
/// the document or a tier says now. A `script` node writes the same keys, empty.
pub fn freeze(
    node_started: &mut event::Event,
    agent: Option<&NodeAgent>,
    skipped_skills: &[SkippedSkill],
) {
    let Some(payload) = node_started.payload.as_mut() else {
        return;
    };
    let resolved = agent.map(|a| &a.resolved);
    let combo = resolved.map(|r| &r.combo);
    // #550/ADR-0046, #424: the effort is stored with the model, since the
    // levels and the default both vary per model.
    payload["harness"] = serde_json::json!(combo.map(|c| &c.harness));
    payload["model"] = serde_json::json!(combo.and_then(|c| c.model.as_ref()));
    payload["effort"] = serde_json::json!(combo.and_then(|c| c.effort.as_ref()));
    // CORE-381: the tier that supplied the combination, and the profile it
    // named: a later change of a Défaut or a profile never rewrites them.
    payload["agent_tier"] = serde_json::json!(resolved.map(|r| r.tier));
    payload["agent_profile_id"] = serde_json::json!(resolved.and_then(|r| match &r.via {
        Via::Profile { profile_id } => Some(profile_id),
        _ => None,
    }));
    payload["agent_custom"] = serde_json::json!(resolved.is_some_and(|r| r.via == Via::Custom));
    // #669/ADR-0062: the skills actifs with their origin tier, and the ids the
    // bank no longer had. #672: what the delivery could not write into the
    // worktree (a versioned homonym, an occupied path, content gone). The node
    // runs without those, and the node view says so.
    payload["skills"] = serde_json::json!(agent.map(|a| &a.skills.skills));
    payload["missing_skills"] =
        serde_json::json!(agent.map(|a| a.skills.missing.as_slice()).unwrap_or(&[]));
    payload["skipped_skills"] = serde_json::json!(skipped_skills);
    // #473: the pinned Claude Code session (`claude --session-id <uuid>`), by
    // which the sweep finds the transcript and the resume path re-enters it.
    // `null` on every pre-#473 row (newest-mtime resolution, bare `--continue`).
    payload["session_id"] = serde_json::json!(agent.and_then(|a| a.session_id.as_ref()));
}
