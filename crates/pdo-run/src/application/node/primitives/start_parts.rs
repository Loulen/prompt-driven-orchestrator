//! What the start primitive takes and hands back, and the reads it makes of
//! the Run.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use pdo_runner::application::{LaunchError, Runner};
use pdo_runner::domain::contract::{NodeCommand, Sequenced};

use crate::application::node::spawn::agent::NodeAgent;
use crate::application::ports::NodeSkills;
use crate::domain::state::NodeStatus;
use crate::domain::{blackboard, event, state};
use pdo_pipeline::domain::pipeline::{self, PipelineDef};

use super::PrimitiveOutcome;

pub struct StartNodeParams<'a> {
    pub run_id: &'a str,
    pub node_id: &'a str,
    pub iter: i64,
    pub overrides: Option<HashMap<String, PathBuf>>,
    pub pipeline: &'a PipelineDef,
    pub run_state: &'a state::RunState,
    pub artifacts_dir: &'a Path,
    pub worktree_dir: &'a Path,
    pub repo_root: &'a Path,
    pub pipeline_path: &'a Path,
    pub resolved_vars: &'a HashMap<String, serde_yaml::Value>,
    pub daemon_port: u16,
    /// The Runner that prepares the NodeRun's workspace and launches its
    /// session (CORE-387).
    pub runner: &'a dyn Runner,
    /// The Tentative this start opens: one past the attempts the log holds for
    /// the iteration (`crate::domain::attempt::next_attempt`).
    pub attempt: u32,
    /// The agent the node launches on, resolved by the caller
    /// ([`crate::application::node::spawn::agent::resolve`], as the scheduler's
    /// spawn): `start_node` is sync and DB-less. `None` for a `script` node.
    pub agent: Option<NodeAgent>,
    /// Delivers the agent's skills into the tree the node works in.
    pub skills: &'a dyn NodeSkills,
    /// Turn-end auto-completion (ADR-0043), pre-resolved like
    /// [`Self::agent`]. `start_node` ANDs `!is_script` so a `script` node
    /// never arms the `Stop` hook. Must be wired here as well as in `spawn_node`,
    /// or a manual force-spawn silently ignores the instance default.
    pub inject_hook: bool,
    /// What the extensions add to this launch (API 0.8), pre-resolved by the
    /// caller like [`Self::agent`]: `start_node` is sync.
    pub extension: pdo_kernel::extension_host::NodeContribution,
    /// CORE-382: the four layers of the declared variables, read by the caller
    /// (async); their tokens are replaced here, once the working dir is known.
    pub declared_layers: crate::application::node::declared_env::DeclaredLayers,
}

/// Everything needed to launch the node's tmux session, once its reservation has
/// been appended (#485, ADR-0038).
///
/// **Why this type exists at all.** A live tmux session with no reservation in
/// the event log is exactly the state the orphan sweep kills on sight. Making the
/// spawn an *intention* the caller executes only after the append puts that order
/// in the type, so the wrong order is not expressible. Don't collapse it back
/// into a direct spawn.
pub struct StartNodeSpawn {
    pub session_name: String,
    /// The Commande de nœud the Runner launches (CORE-387).
    pub(in crate::application) command: NodeCommand,
    /// The sub-worktree and its branch this start made, reaped should the
    /// launch fail.
    pub(in crate::application) created: Option<(PathBuf, String)>,
}

impl StartNodeSpawn {
    /// Launch the session. **Call this only after the `NodeStarted` event has been
    /// appended** (ADR-0038) — see the type's doc-comment.
    ///
    /// The deliberate trade: if the append succeeds and this fails, the run has a
    /// `NodeStarted` with no session, which the caller records
    /// ([`crate::application::node::spawn::launch_failed`]) rather than the silent
    /// orphan of the other order.
    pub fn execute(&self, runner: &dyn Runner) -> Result<Sequenced, LaunchError> {
        runner.launch_node(&self.command)
    }

    /// The Tentative it launches.
    pub fn key(&self) -> &pdo_runner::AttemptKey {
        &self.command.key
    }
}

pub struct StartNodeResult {
    pub outcome: PrimitiveOutcome,
    pub events: Vec<event::Event>,
    /// The session to launch, or `None` when there is nothing to launch. Execute
    /// it **after** appending `events` (ADR-0038).
    pub spawn: Option<StartNodeSpawn>,
}

pub(super) fn has_node_started_event(
    run_state: &state::RunState,
    node_id: &str,
    iter: i64,
) -> bool {
    if let Some(node) = run_state.nodes.get(node_id) {
        // `Interrupted` says nothing here: a launch that failed never started its
        // lap (CORE-684). A lap that did start has its row, read below.
        let never_started = matches!(node.status, NodeStatus::Pending | NodeStatus::Interrupted);
        if node.iter == iter && !never_started {
            return true;
        }
        if node
            .iterations
            .iter()
            .any(|it| it.iter == iter && it.status != NodeStatus::Pending)
        {
            return true;
        }
    }
    false
}

pub(super) fn resolve_inputs(
    params: &StartNodeParams<'_>,
    node: &pipeline::NodeDef,
) -> HashMap<String, String> {
    // Don't re-derive the iteration decision here: it lives in
    // `input_resolution::resolve_consumer_inputs` (latest-COMPLETED iter for a
    // single wire, COMPLETED iters for a `repeated` pool — never a raw `iter-*`
    // disk glob). This path only layers overrides and the entry-node `task`
    // fallback on top; a `repeated` pool flattens to a `\n`-joined string.
    let pipeline = crate::application::scheduler::inputs_read::pipeline_as_read(
        params.pipeline,
        params.run_state,
        params.node_id,
        params.iter,
        params.artifacts_dir,
        params.resolved_vars,
    );
    let source_iters = crate::domain::input_resolution::resolved_source_iters(
        &pipeline,
        params.run_state,
        params.node_id,
        params.iter,
    );
    let repeated_iters = crate::domain::input_resolution::resolved_repeated_iters(
        &pipeline,
        params.run_state,
        params.node_id,
    );
    let resolved = crate::domain::input_resolution::resolve_consumer_inputs(
        &pipeline,
        params.artifacts_dir,
        params.node_id,
        params.iter,
        &source_iters,
        &repeated_iters,
    );
    // First resolved input per target port — preserves the previous
    // first-matching-edge semantics when several edges share a target port.
    let mut by_port: HashMap<&str, &crate::domain::input_resolution::ResolvedInput> =
        HashMap::new();
    for r in &resolved {
        by_port.entry(r.port.as_str()).or_insert(r);
    }

    let mut input_paths = HashMap::new();

    // #486 / #600: overrides win over any edge resolution AND cover **emergent**
    // input ports. An `Agent`/`Script` node declares no `inputs`
    // (its inputs are derived from incoming edges), so keying overrides only off
    // `node.inputs` would silently drop an operator's dummy input on exactly those
    // nodes. Insert every override first — the declared-port loop below then fills
    // the rest without clobbering a port an override already set.
    if let Some(ov) = params.overrides.as_ref() {
        for (port, path) in ov {
            input_paths.insert(port.clone(), path.to_string_lossy().to_string());
        }
    }

    for input_port in &node.inputs {
        if input_paths.contains_key(&input_port.name) {
            continue;
        }

        if let Some(r) = by_port.get(input_port.name.as_str()) {
            let joined = r
                .paths
                .iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect::<Vec<_>>()
                .join("\n");
            input_paths.insert(input_port.name.clone(), joined);
        } else if input_port.name == "task" {
            let path = blackboard::input_path(params.artifacts_dir);
            input_paths.insert(input_port.name.clone(), path.to_string_lossy().to_string());
        }
    }

    input_paths
}

pub(super) fn node_type_str(nt: &pipeline::NodeType) -> &'static str {
    nt.as_str()
}
