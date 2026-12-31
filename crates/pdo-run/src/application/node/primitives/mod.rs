//! The node primitives (ADR-0009, layer 2): start, stop, invalidate, inject
//! outputs — atomic, no scheduling.

use crate::domain::event;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

use pdo_runner::application::sessions::Sessions;

use crate::domain::blackboard;
use crate::domain::event::EventKind;
use crate::domain::lap_reset::{LapReset, LapScope};
use crate::domain::loop_region::ReplayedCollection;
use pdo_pipeline::domain::pipeline::PipelineDef;

mod start;
mod start_parts;
mod start_prep;

pub use start::start_node;
pub use start_parts::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PrimitiveOutcome {
    Executed,
    AlreadyDone,
    Rejected { reason: String },
}

/// The reason of a stop a user's gesture asked for.
pub const STOPPED_BY_USER: &str = "stopped_by_user";

pub struct StopNodeParams<'a> {
    pub run_id: &'a str,
    pub node_id: &'a str,
    pub iter: i64,
    /// Why, as the node's banner shows it.
    pub reason: &'a str,
}

#[allow(dead_code)]
pub struct StopNodeResult {
    pub outcome: PrimitiveOutcome,
    pub events: Vec<event::Event>,
}

/// The stop of a running node, as its Run's log records it. Its session is
/// not touched: the caller records the stop first, then stops the session
/// ([`kill_stopped_session`], or the reap of its pane). On a provided Runner the session's gestures run
/// one at a time, so its kill waits for a launch in progress; recorded only
/// after it, the stop let the liveness sweep read the session dead meanwhile
/// and interrupt the node (CORE-526).
pub fn stop_node(params: &StopNodeParams<'_>) -> StopNodeResult {
    let stopped_event = event::Event {
        id: None,
        run_id: params.run_id.to_string(),
        ts: pdo_kernel::clock::now_iso(),
        kind: EventKind::NodeStopped,
        node_id: Some(params.node_id.to_string()),
        iter: Some(params.iter),
        payload: Some(serde_json::json!({
            "reason": params.reason,
        })),
    };

    StopNodeResult {
        outcome: PrimitiveOutcome::Executed,
        events: vec![stopped_event],
    }
}

/// Stop the session of iteration `iter` of `node_id`, once its stop is
/// recorded ([`stop_node`]). Idempotent: a session already gone stays so.
pub fn kill_stopped_session(sessions: &dyn Sessions, run_id: &str, node_id: &str, iter: i64) {
    sessions.kill_session(&pdo_session::domain::names::node_session_name(
        run_id, node_id, iter,
    ));
}

pub struct InvalidateNodesParams<'a> {
    pub run_id: &'a str,
    pub node_ids: &'a [String],
    pub artifacts_dir: &'a Path,
    /// The nodes reset whose files stay on disk: the members of a loop a
    /// Retry upstream moves to its next lap (`loop_relap`), whose next laps
    /// write the next `iter-*` folders.
    pub keep_artifacts: &'a [String],
    /// The nodes some laps of which only are reset, by a Retry inside their
    /// loop: the other laps keep their files. Any other node is reset whole.
    pub lap: Option<&'a LapReset>,
    /// The collections played again whole: the reset of the entry of each says
    /// so, even when that entry never ran (its list was empty).
    pub collections: &'a [ReplayedCollection],
}

#[allow(dead_code)]
pub struct InvalidateNodesResult {
    pub outcome: PrimitiveOutcome,
    pub events: Vec<event::Event>,
    pub deleted: Vec<PathBuf>,
}

pub fn invalidate_nodes(params: &InvalidateNodesParams<'_>) -> InvalidateNodesResult {
    if params.node_ids.is_empty() {
        return InvalidateNodesResult {
            outcome: PrimitiveOutcome::Executed,
            events: vec![],
            deleted: vec![],
        };
    }

    let mut events = Vec::new();
    let mut deleted = Vec::new();

    for node_id in params.node_ids {
        let scope = params.lap.and_then(|lap| lap.scope_of(node_id));
        let mut payload = serde_json::json!({ "reason": "invalidated" });
        match scope {
            Some(LapScope::From(lap)) => payload["from_lap"] = lap.into(),
            Some(LapScope::Only(lap)) => payload["lap"] = lap.into(),
            None => {}
        }
        if let Some(replayed) = params.collections.iter().find(|c| c.entry == *node_id) {
            payload["collection"] = replayed.region_id.as_str().into();
        }
        events.push(event::Event {
            id: None,
            run_id: params.run_id.to_string(),
            ts: pdo_kernel::clock::now_iso(),
            kind: EventKind::NodeInvalidated,
            node_id: Some(node_id.clone()),
            iter: None,
            payload: Some(payload),
        });

        if params.keep_artifacts.contains(node_id) {
            continue;
        }
        for path in reset_paths(params.artifacts_dir, node_id, scope) {
            let removed = if path.is_dir() {
                std::fs::remove_dir_all(&path)
            } else {
                std::fs::remove_file(&path)
            };
            match removed {
                Ok(()) => deleted.push(path),
                Err(e) => tracing::warn!("failed to remove artifacts for {node_id}: {e}"),
            }
        }
    }

    InvalidateNodesResult {
        outcome: PrimitiveOutcome::Executed,
        events,
        deleted,
    }
}

/// What the reset of `node_id` deletes on disk: its whole folder, or the
/// `iter-K` ones its `scope` covers. An item of a collection keeps its folder
/// and its `_item.md`: the lap that starts again reads its item there, and the
/// fan-out is never played again to write it back.
pub fn reset_paths(artifacts_dir: &Path, node_id: &str, scope: Option<LapScope>) -> Vec<PathBuf> {
    let node_dir = artifacts_dir.join(node_id);
    let entries = |dir: &Path| {
        let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
        entries.map(|entry| entry.path())
    };
    let scope = match scope {
        None => return node_dir.exists().then_some(node_dir).into_iter().collect(),
        Some(LapScope::Only(item)) => {
            let mut written: Vec<PathBuf> = entries(&node_dir.join(format!("iter-{item}")))
                .filter(|path| !path.ends_with(blackboard::ITEM_FILE))
                .collect();
            written.sort();
            return written;
        }
        Some(from) => from,
    };
    let lap_of = |dir: &Path| -> Option<i64> {
        let name = dir.file_name()?.to_str()?;
        name.strip_prefix("iter-")?.parse().ok()
    };
    let mut folders: Vec<PathBuf> = entries(&node_dir)
        .filter(|dir| lap_of(dir).is_some_and(|lap| scope.covers(lap)))
        .collect();
    folders.sort();
    folders
}

pub struct InjectOutputsParams<'a> {
    pub node_id: &'a str,
    pub iter: i64,
    pub artifacts: &'a HashMap<String, String>,
    pub artifacts_dir: &'a Path,
}

#[allow(dead_code)]
pub struct InjectOutputsResult {
    pub outcome: PrimitiveOutcome,
    pub written_paths: Vec<PathBuf>,
}

#[allow(dead_code)]
pub fn inject_outputs(params: &InjectOutputsParams<'_>) -> InjectOutputsResult {
    if params.artifacts.is_empty() {
        return InjectOutputsResult {
            outcome: PrimitiveOutcome::Executed,
            written_paths: vec![],
        };
    }

    let mut written_paths = Vec::new();

    for (port_name, content) in params.artifacts {
        let port_d =
            blackboard::port_dir(params.artifacts_dir, params.node_id, params.iter, port_name);
        if let Err(e) = std::fs::create_dir_all(&port_d) {
            return InjectOutputsResult {
                outcome: PrimitiveOutcome::Rejected {
                    reason: format!("failed to create port directory for {port_name}: {e}"),
                },
                written_paths,
            };
        }

        let file_path = port_d.join("output.md");
        if let Err(e) = std::fs::write(&file_path, content) {
            return InjectOutputsResult {
                outcome: PrimitiveOutcome::Rejected {
                    reason: format!("failed to write artifact for {port_name}: {e}"),
                },
                written_paths,
            };
        }

        written_paths.push(file_path);
    }

    InjectOutputsResult {
        outcome: PrimitiveOutcome::Executed,
        written_paths,
    }
}

/// Deposits a *skipped* node's outputs so a downstream resolver finds a concrete
/// (if empty) artifact rather than a missing file that reads as "not produced".
/// The port set is every declared ordinary output port plus every distinct source
/// port the node's outgoing edges read; a node with neither still gets a single
/// default `output` port. A live artifact (ADR-0089) is no port: it gets
/// nothing, and an override naming one is ignored.
pub fn write_skip_outputs(
    pipeline: &PipelineDef,
    node_id: &str,
    iter: i64,
    overrides: &HashMap<String, String>,
    artifacts_dir: &Path,
) -> Result<Vec<String>, String> {
    let ports = skip_output_ports(pipeline, node_id);
    deposit_skip_outputs(node_id, iter, &ports, overrides, artifacts_dir)?;
    Ok(ports)
}

/// [`write_skip_outputs`] for a skip nobody asked for: a port whose folder
/// already holds a file keeps it as it is, and gets no empty output beside it.
pub fn write_missing_skip_outputs(
    pipeline: &PipelineDef,
    node_id: &str,
    iter: i64,
    artifacts_dir: &Path,
) -> Result<(), String> {
    let ports: Vec<String> = skip_output_ports(pipeline, node_id)
        .into_iter()
        .filter(|port| {
            let folder = blackboard::port_dir(artifacts_dir, node_id, iter, port);
            !std::fs::read_dir(folder).is_ok_and(|mut files| files.next().is_some())
        })
        .collect();
    deposit_skip_outputs(node_id, iter, &ports, &HashMap::new(), artifacts_dir)
}

/// Undo [`write_missing_skip_outputs`]: the empty outputs go, with the folders
/// they leave empty. Any other file stays, such as the one a user injected or
/// the inputs a Start overrides.
pub fn remove_skip_outputs(pipeline: &PipelineDef, node_id: &str, iter: i64, artifacts_dir: &Path) {
    for port in skip_output_ports(pipeline, node_id) {
        let file = blackboard::artifact_path(artifacts_dir, node_id, iter, &port);
        if !std::fs::metadata(&file).is_ok_and(|meta| meta.len() == 0) {
            continue;
        }
        if let Err(e) = std::fs::remove_file(&file) {
            tracing::warn!("failed to remove the skip output {}: {e}", file.display());
            continue;
        }
        // The port's folder, its iteration's, then the node's: `remove_dir`
        // refuses the first one that still holds something.
        let _ = file
            .ancestors()
            .skip(1)
            .take(3)
            .try_for_each(std::fs::remove_dir);
    }
}

/// The ports a skipped node leaves an output for.
fn skip_output_ports(pipeline: &PipelineDef, node_id: &str) -> Vec<String> {
    let mut ports: Vec<String> = Vec::new();
    if let Some(node) = pipeline.nodes.iter().find(|n| n.id == node_id) {
        for out in &node.outputs {
            if !ports.contains(&out.name) {
                ports.push(out.name.clone());
            }
        }
    }
    // Every port an outgoing edge CARRIES needs a skip artifact, not just the
    // primary one: a multi-port edge (ADR-0073) resolves one input per port
    // downstream, so skipping the node must leave one file per port behind.
    for e in pipeline.edges.iter().filter(|e| e.source.node == node_id) {
        for port in &e.source.ports {
            if !ports.contains(port) {
                ports.push(port.clone());
            }
        }
    }
    if ports.is_empty() {
        ports.push("output".to_string());
    }
    ports
}

fn deposit_skip_outputs(
    node_id: &str,
    iter: i64,
    ports: &[String],
    overrides: &HashMap<String, String>,
    artifacts_dir: &Path,
) -> Result<(), String> {
    let artifacts: HashMap<String, String> = ports
        .iter()
        .map(|port| {
            (
                port.clone(),
                overrides.get(port).cloned().unwrap_or_default(),
            )
        })
        .collect();
    let inject = inject_outputs(&InjectOutputsParams {
        node_id,
        iter,
        artifacts: &artifacts,
        artifacts_dir,
    });
    match inject.outcome {
        PrimitiveOutcome::Rejected { reason } => Err(reason),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An embedded Runner over in-memory tmux, launching `exec true`, for the
    /// life of the test binary.
    fn test_runner() -> &'static pdo_runner::adapters::embedded::EmbeddedRunner {
        use std::sync::OnceLock;
        static RUNNER: OnceLock<std::sync::Arc<pdo_runner::adapters::embedded::EmbeddedRunner>> =
            OnceLock::new();
        RUNNER.get_or_init(pdo_runner::adapters::embedded::testing::reads)
    }
    use crate::application::node::spawn::agent::NodeAgent;
    use crate::application::ports::{BoxFuture, NodeSkills};
    use crate::domain::state::IterationInfo;
    use crate::domain::state::NodeState;
    use crate::domain::state::NodeStatus;
    use crate::domain::state::RunState;
    use pdo_pipeline::domain::pipeline::{
        EdgeDef, EdgeEndpoint, EdgeSource, NodeDef, NodeType, Port, PortType,
    };
    use pretty_assertions::assert_eq;
    use std::collections::HashMap;

    /// The agent of a node nobody chose one for: `claude`, no skill.
    fn on_claude() -> Option<NodeAgent> {
        use pdo_harness::{agent_choice, registry};
        Some(NodeAgent {
            resolved: agent_choice::resolve(
                &Default::default(),
                &Default::default(),
                agent_choice::DEFAULT_PROFILE_ID,
            ),
            descriptor: registry::claude(),
            set_env: Vec::new(),
            skills: Default::default(),
            session_id: None,
        })
    }

    struct NoSkills;

    impl NodeSkills for NoSkills {
        fn bank_names(&self) -> BoxFuture<'_, std::collections::BTreeMap<String, String>> {
            Box::pin(async { Default::default() })
        }
        fn deliver(
            &self,
            _: &Path,
            _: &Path,
            _: &str,
            _: &[pdo_skill::domain::selection::ActiveSkill],
        ) -> anyhow::Result<Vec<pdo_skill::domain::delivery::SkippedSkill>> {
            Ok(Vec::new())
        }
        fn withdraw(&self, _: &Path, _: &str) -> anyhow::Result<()> {
            Ok(())
        }
    }

    fn make_node(id: &str, node_type: NodeType, inputs: &[&str], outputs: &[&str]) -> NodeDef {
        NodeDef {
            free_live_artifacts: false,
            live_artifacts: Vec::new(),
            skills: Vec::new(),
            // #653: these fixtures exercise graph wiring, not worktrees — a
            // shared-worktree node keeps them out of `git worktree add` on a
            // scratch dir. Isolation-sensitive tests state `Some(true)`.
            isolated_worktree: Some(false),
            id: id.into(),
            name: id.into(),
            node_type,
            inputs: inputs
                .iter()
                .map(|n| Port {
                    name: (*n).into(),
                    port_type: PortType::Markdown,
                    frontmatter: None,
                    when: None,
                    description: None,
                    instructions: None,
                    required: false,
                })
                .collect(),
            outputs: outputs
                .iter()
                .map(|n| Port {
                    name: (*n).into(),
                    port_type: PortType::Markdown,
                    frontmatter: None,
                    when: None,
                    description: None,
                    instructions: None,
                    required: false,
                })
                .collect(),
            interactive: false,
            view: None,
            max_iter: None,
            over: None,
            pin_harness: None,
            harnesses: Default::default(),
            agent_choice: None,
            auto_fail: None,
            orchestrator: false,
            on_demand: false,
            interface_template: None,
        }
    }

    fn make_node_with_repeated_input(id: &str, port_name: &str) -> NodeDef {
        NodeDef {
            free_live_artifacts: false,
            live_artifacts: Vec::new(),
            skills: Vec::new(),
            isolated_worktree: None,
            id: id.into(),
            name: id.into(),
            node_type: NodeType::Agent,
            inputs: vec![Port {
                name: port_name.into(),
                port_type: PortType::Markdown,
                frontmatter: None,
                when: None,
                description: None,
                instructions: None,
                required: false,
            }],
            outputs: vec![Port {
                name: "out".into(),
                port_type: PortType::Markdown,
                frontmatter: None,
                when: None,
                description: None,
                instructions: None,
                required: false,
            }],
            interactive: false,
            view: None,
            max_iter: None,
            over: None,
            pin_harness: None,
            harnesses: Default::default(),
            agent_choice: None,
            auto_fail: None,
            orchestrator: false,
            on_demand: false,
            interface_template: None,
        }
    }

    fn make_edge(src_node: &str, src_port: &str, tgt_node: &str, tgt_port: &str) -> EdgeDef {
        EdgeDef {
            source: EdgeSource::single(src_node, src_port),
            target: EdgeEndpoint {
                node: tgt_node.into(),
                port: tgt_port.into(),
            },
            reason: None,
            when: None,
            is_else: false,
            repeated: false,
            ..Default::default()
        }
    }

    fn empty_run_state() -> RunState {
        RunState::new("run-1".into(), "test".into())
    }

    fn running_node(id: &str, iter: i64) -> NodeState {
        NodeState {
            missing_skills: Vec::new(),
            skipped_skills: Vec::new(),
            declared_env: Vec::new(),
            agent: None,
            skills: None,
            isolated_worktree: None,
            harness: None,
            cost: None,
            node_id: id.into(),
            status: NodeStatus::Running,
            iter,
            started_at: Some("t0".into()),
            completed_at: None,
            failure_reason: None,
            skip_reason: None,
            pruned: false,
            iterations: vec![IterationInfo {
                iter,
                status: NodeStatus::Running,
                started_at: Some("t0".into()),
                completed_at: None,
                interactive: false,
                completion_released: false,
                waited_ms: 0,
                open_wait_since: None,
                awaiting: None,
            }],
            frontmatter_retries: 0,
            frontmatter_violations: Vec::new(),
            missing_outputs: Vec::new(),
            delivery: None,
            awaiting: None,
            set_aside: false,
        }
    }

    fn completed_node(id: &str, iter: i64) -> NodeState {
        NodeState {
            missing_skills: Vec::new(),
            skipped_skills: Vec::new(),
            declared_env: Vec::new(),
            agent: None,
            skills: None,
            isolated_worktree: None,
            harness: None,
            cost: None,
            node_id: id.into(),
            status: NodeStatus::Completed,
            iter,
            started_at: Some("t0".into()),
            completed_at: Some("t1".into()),
            failure_reason: None,
            skip_reason: None,
            pruned: false,
            iterations: vec![IterationInfo {
                iter,
                status: NodeStatus::Completed,
                started_at: Some("t0".into()),
                completed_at: Some("t1".into()),
                interactive: false,
                completion_released: false,
                waited_ms: 0,
                open_wait_since: None,
                awaiting: None,
            }],
            frontmatter_retries: 0,
            frontmatter_violations: Vec::new(),
            missing_outputs: Vec::new(),
            delivery: None,
            awaiting: None,
            set_aside: false,
        }
    }

    fn pending_node(id: &str) -> NodeState {
        NodeState {
            missing_skills: Vec::new(),
            skipped_skills: Vec::new(),
            declared_env: Vec::new(),
            agent: None,
            skills: None,
            isolated_worktree: None,
            harness: None,
            cost: None,
            node_id: id.into(),
            status: NodeStatus::Pending,
            iter: 1,
            started_at: None,
            completed_at: None,
            failure_reason: None,
            skip_reason: None,
            pruned: false,
            iterations: Vec::new(),
            frontmatter_retries: 0,
            frontmatter_violations: Vec::new(),
            missing_outputs: Vec::new(),
            delivery: None,
            awaiting: None,
            set_aside: false,
        }
    }

    #[test]
    fn start_node_already_started_returns_already_done() {
        let pipeline = PipelineDef {
            name: "test".into(),
            version: None,
            variables: HashMap::new(),
            nodes: vec![make_node("worker", NodeType::Agent, &["task"], &["out"])],
            edges: vec![],
            loops: Vec::new(),
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        };

        let mut run_state = empty_run_state();
        run_state
            .nodes
            .insert("worker".into(), running_node("worker", 1));

        let tmp = tempfile::tempdir().unwrap();
        let artifacts_dir = tmp.path().join("artifacts");
        std::fs::create_dir_all(&artifacts_dir).unwrap();

        let params = StartNodeParams {
            run_id: "run-1",
            node_id: "worker",
            iter: 1,
            overrides: None,
            pipeline: &pipeline,
            run_state: &run_state,
            artifacts_dir: &artifacts_dir,
            worktree_dir: tmp.path(),
            repo_root: tmp.path(),
            pipeline_path: &tmp.path().join("pipeline.yaml"),
            resolved_vars: &HashMap::new(),
            daemon_port: 5172,
            runner: test_runner(),
            attempt: 1,
            agent: on_claude(),
            skills: &NoSkills,
            inject_hook: false,
            extension: Default::default(),
            declared_layers: Default::default(),
        };

        let result = start_node(&params);
        assert_eq!(result.outcome, PrimitiveOutcome::AlreadyDone);
        assert!(result.events.is_empty());
    }

    #[test]
    fn start_node_unknown_node_returns_rejected() {
        let pipeline = PipelineDef {
            name: "test".into(),
            version: None,
            variables: HashMap::new(),
            nodes: vec![],
            edges: vec![],
            loops: Vec::new(),
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        };

        let run_state = empty_run_state();
        let tmp = tempfile::tempdir().unwrap();

        let params = StartNodeParams {
            run_id: "run-1",
            node_id: "nonexistent",
            iter: 1,
            overrides: None,
            pipeline: &pipeline,
            run_state: &run_state,
            artifacts_dir: &tmp.path().join("artifacts"),
            worktree_dir: tmp.path(),
            repo_root: tmp.path(),
            pipeline_path: &tmp.path().join("pipeline.yaml"),
            resolved_vars: &HashMap::new(),
            daemon_port: 5172,
            runner: test_runner(),
            attempt: 1,
            agent: on_claude(),
            skills: &NoSkills,
            inject_hook: false,
            extension: Default::default(),
            declared_layers: Default::default(),
        };

        let result = start_node(&params);
        assert!(matches!(result.outcome, PrimitiveOutcome::Rejected { .. }));
    }

    #[test]
    fn start_node_arms_the_stop_hook_for_an_agent_when_enabled() {
        let pipeline = PipelineDef {
            name: "test".into(),
            version: None,
            variables: HashMap::new(),
            nodes: vec![make_node("worker", NodeType::Agent, &[], &["out"])],
            edges: vec![],
            loops: Vec::new(),
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        };
        let run_state = empty_run_state();
        let tmp = tempfile::tempdir().unwrap();
        let artifacts_dir = tmp.path().join("artifacts");
        std::fs::create_dir_all(&artifacts_dir).unwrap();

        let params = StartNodeParams {
            run_id: "run-1",
            node_id: "worker",
            iter: 1,
            overrides: None,
            pipeline: &pipeline,
            run_state: &run_state,
            artifacts_dir: &artifacts_dir,
            worktree_dir: tmp.path(),
            repo_root: tmp.path(),
            pipeline_path: &tmp.path().join("pipeline.yaml"),
            resolved_vars: &HashMap::new(),
            daemon_port: 5172,
            runner: test_runner(),
            attempt: 1,
            agent: on_claude(),
            skills: &NoSkills,
            inject_hook: true,
            extension: Default::default(),
            declared_layers: Default::default(),
        };
        let result = start_node(&params);
        assert_eq!(result.outcome, PrimitiveOutcome::Executed);
        assert!(
            result.spawn.unwrap().command.turn_end_hook,
            "an agent node must arm the Stop hook when the setting is on"
        );
    }

    /// #810 / ADR-0069 §1 — the start primitive emits ONE event for an
    /// interactive node: its `NodeStarted`. The spawn wait of #588 is gone, so a
    /// fresh interactive node projects `running` and Stats never sees an
    /// attente with no cause. The same payload freezes the node's **genre**
    /// (`interactive` + `orchestrator`, ADR-0007), which Performance filters on.
    #[test]
    fn start_node_emits_no_wait_at_spawn_and_freezes_the_node_kind() {
        let mut interactive_orchestrator = make_node("griller", NodeType::Agent, &[], &["out"]);
        interactive_orchestrator.interactive = true;
        interactive_orchestrator.orchestrator = true;
        let pipeline = PipelineDef {
            name: "test".into(),
            version: None,
            variables: HashMap::new(),
            nodes: vec![interactive_orchestrator],
            edges: vec![],
            loops: Vec::new(),
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        };
        let run_state = empty_run_state();
        let tmp = tempfile::tempdir().unwrap();
        let artifacts_dir = tmp.path().join("artifacts");
        std::fs::create_dir_all(&artifacts_dir).unwrap();

        let params = StartNodeParams {
            run_id: "run-1",
            node_id: "griller",
            iter: 1,
            overrides: None,
            pipeline: &pipeline,
            run_state: &run_state,
            artifacts_dir: &artifacts_dir,
            worktree_dir: tmp.path(),
            repo_root: tmp.path(),
            pipeline_path: &tmp.path().join("pipeline.yaml"),
            resolved_vars: &HashMap::new(),
            daemon_port: 5172,
            runner: test_runner(),
            attempt: 1,
            agent: on_claude(),
            skills: &NoSkills,
            inject_hook: true,
            extension: Default::default(),
            declared_layers: Default::default(),
        };
        let result = start_node(&params);

        assert_eq!(result.outcome, PrimitiveOutcome::Executed);
        assert_eq!(
            result
                .events
                .iter()
                .map(|e| e.kind.clone())
                .collect::<Vec<_>>(),
            vec![EventKind::NodeStarted],
            "no NodeAwaitingUser at spawn, interactive or not (ADR-0069 §1)"
        );
        let payload = result.events[0].payload.as_ref().unwrap();
        assert_eq!(payload["interactive"], serde_json::json!(true));
        assert_eq!(payload["orchestrator"], serde_json::json!(true));
    }

    #[test]
    fn start_node_never_arms_the_stop_hook_for_a_script() {
        // A `script` node must never carry the hook, whatever the setting says.
        let pipeline = PipelineDef {
            name: "test".into(),
            version: None,
            variables: HashMap::new(),
            nodes: vec![make_node("builder", NodeType::Script, &[], &["out"])],
            edges: vec![],
            loops: Vec::new(),
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        };
        let run_state = empty_run_state();
        let tmp = tempfile::tempdir().unwrap();
        let artifacts_dir = tmp.path().join("artifacts");
        std::fs::create_dir_all(&artifacts_dir).unwrap();
        let pipeline_path = tmp.path().join("pipeline.yaml");
        let body_file =
            pdo_pipeline::domain::pipeline::canonical_prompt_path(&pipeline_path, "builder");
        std::fs::create_dir_all(body_file.parent().unwrap()).unwrap();
        std::fs::write(&body_file, "echo hi > \"$PDO_OUTPUT_OUT\"\n").unwrap();

        let params = StartNodeParams {
            run_id: "run-1",
            node_id: "builder",
            iter: 1,
            overrides: None,
            pipeline: &pipeline,
            run_state: &run_state,
            artifacts_dir: &artifacts_dir,
            worktree_dir: tmp.path(),
            repo_root: tmp.path(),
            pipeline_path: &pipeline_path,
            resolved_vars: &HashMap::new(),
            daemon_port: 5172,
            runner: test_runner(),
            attempt: 1,
            agent: None,
            skills: &NoSkills,
            inject_hook: true,
            extension: Default::default(),
            declared_layers: Default::default(),
        };
        let result = start_node(&params);
        assert_eq!(result.outcome, PrimitiveOutcome::Executed);
        assert!(
            !result.spawn.unwrap().command.turn_end_hook,
            "a script node must never arm the Stop hook"
        );
    }

    #[test]
    fn start_node_tells_a_claude_agent_its_question_dialog_declares_the_wait() {
        // CORE-350: the default harness (`claude`) declares a native question
        // tool PDO frames, so the preamble says not to run `pdo wait-user`
        // before the dialog — read off the catalogue at the start.
        let pipeline = PipelineDef {
            name: "test".into(),
            version: None,
            variables: HashMap::new(),
            nodes: vec![make_node("builder", NodeType::Agent, &[], &["out"])],
            edges: vec![],
            loops: Vec::new(),
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        };
        let run_state = empty_run_state();
        let tmp = tempfile::tempdir().unwrap();
        let artifacts_dir = tmp.path().join("artifacts");
        std::fs::create_dir_all(&artifacts_dir).unwrap();
        let pipeline_path = tmp.path().join("pipeline.yaml");

        let params = StartNodeParams {
            run_id: "run-1",
            node_id: "builder",
            iter: 1,
            overrides: None,
            pipeline: &pipeline,
            run_state: &run_state,
            artifacts_dir: &artifacts_dir,
            worktree_dir: tmp.path(),
            repo_root: tmp.path(),
            pipeline_path: &pipeline_path,
            resolved_vars: &HashMap::new(),
            daemon_port: 5172,
            runner: test_runner(),
            attempt: 1,
            agent: on_claude(),
            skills: &NoSkills,
            inject_hook: false,
            extension: Default::default(),
            declared_layers: Default::default(),
        };
        let result = start_node(&params);
        assert_eq!(result.outcome, PrimitiveOutcome::Executed);
        let prompt = result.spawn.unwrap().command.prompt;
        assert!(
            prompt.contains("do not run `pdo wait-user` before the dialog"),
            "{prompt}"
        );
    }

    #[test]
    fn start_node_precreates_an_agents_output_dir() {
        // CORE-575: the Start button spawns an agent whose `out` port folder
        // already exists, as the scheduler's spawn does.
        let pipeline = PipelineDef {
            name: "test".into(),
            version: None,
            variables: HashMap::new(),
            nodes: vec![make_node("builder", NodeType::Agent, &[], &["out"])],
            edges: vec![],
            loops: Vec::new(),
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        };
        let run_state = empty_run_state();
        let tmp = tempfile::tempdir().unwrap();
        let artifacts_dir = tmp.path().join("artifacts");
        let pipeline_path = tmp.path().join("pipeline.yaml");
        let params = StartNodeParams {
            run_id: "run-1",
            node_id: "builder",
            iter: 1,
            overrides: None,
            pipeline: &pipeline,
            run_state: &run_state,
            artifacts_dir: &artifacts_dir,
            worktree_dir: tmp.path(),
            repo_root: tmp.path(),
            pipeline_path: &pipeline_path,
            resolved_vars: &HashMap::new(),
            daemon_port: 5172,
            runner: test_runner(),
            attempt: 1,
            agent: on_claude(),
            skills: &NoSkills,
            inject_hook: false,
            extension: Default::default(),
            declared_layers: Default::default(),
        };
        let result = start_node(&params);
        assert_eq!(result.outcome, PrimitiveOutcome::Executed);
        assert!(artifacts_dir.join("builder/iter-1/out").is_dir());
    }

    #[test]
    fn start_node_resolves_inputs_from_blackboard() {
        let pipeline = PipelineDef {
            name: "test".into(),
            version: None,
            variables: HashMap::new(),
            nodes: vec![
                make_node("planner", NodeType::Agent, &["task"], &["plan"]),
                make_node("implementer", NodeType::Agent, &["plan"], &["summary"]),
            ],
            edges: vec![make_edge("planner", "plan", "implementer", "plan")],
            loops: Vec::new(),
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        };

        let mut run_state = empty_run_state();
        run_state
            .nodes
            .insert("planner".into(), completed_node("planner", 1));

        let tmp = tempfile::tempdir().unwrap();
        let artifacts_dir = tmp.path().join("artifacts");

        let plan_dir = artifacts_dir.join("planner").join("iter-1").join("plan");
        std::fs::create_dir_all(&plan_dir).unwrap();
        std::fs::write(plan_dir.join("output.md"), "# Plan\nDo the thing").unwrap();

        let node = pipeline
            .nodes
            .iter()
            .find(|n| n.id == "implementer")
            .unwrap();
        let params = StartNodeParams {
            run_id: "run-1",
            node_id: "implementer",
            iter: 1,
            overrides: None,
            pipeline: &pipeline,
            run_state: &run_state,
            artifacts_dir: &artifacts_dir,
            worktree_dir: tmp.path(),
            repo_root: tmp.path(),
            pipeline_path: &tmp.path().join("pipeline.yaml"),
            resolved_vars: &HashMap::new(),
            daemon_port: 5172,
            runner: test_runner(),
            attempt: 1,
            agent: on_claude(),
            skills: &NoSkills,
            inject_hook: false,
            extension: Default::default(),
            declared_layers: Default::default(),
        };

        let input_paths = resolve_inputs(&params, node);
        let plan_path = blackboard::artifact_path(&artifacts_dir, "planner", 1, "plan");
        assert_eq!(
            input_paths.get("plan").unwrap(),
            &plan_path.to_string_lossy().to_string()
        );
    }

    #[test]
    fn start_node_with_overrides_uses_override_path() {
        let pipeline = PipelineDef {
            name: "test".into(),
            version: None,
            variables: HashMap::new(),
            nodes: vec![
                make_node("planner", NodeType::Agent, &["task"], &["plan"]),
                make_node("implementer", NodeType::Agent, &["plan"], &["summary"]),
            ],
            edges: vec![make_edge("planner", "plan", "implementer", "plan")],
            loops: Vec::new(),
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        };

        let run_state = empty_run_state();
        let tmp = tempfile::tempdir().unwrap();
        let artifacts_dir = tmp.path().join("artifacts");
        std::fs::create_dir_all(&artifacts_dir).unwrap();

        let override_path = tmp.path().join("custom_plan.md");
        std::fs::write(&override_path, "# Custom plan").unwrap();

        let mut overrides = HashMap::new();
        overrides.insert("plan".to_string(), override_path.clone());

        let node = pipeline
            .nodes
            .iter()
            .find(|n| n.id == "implementer")
            .unwrap();
        let params = StartNodeParams {
            run_id: "run-1",
            node_id: "implementer",
            iter: 1,
            overrides: Some(overrides),
            pipeline: &pipeline,
            run_state: &run_state,
            artifacts_dir: &artifacts_dir,
            worktree_dir: tmp.path(),
            repo_root: tmp.path(),
            pipeline_path: &tmp.path().join("pipeline.yaml"),
            resolved_vars: &HashMap::new(),
            daemon_port: 5172,
            runner: test_runner(),
            attempt: 1,
            agent: on_claude(),
            skills: &NoSkills,
            inject_hook: false,
            extension: Default::default(),
            declared_layers: Default::default(),
        };

        let input_paths = resolve_inputs(&params, node);
        assert_eq!(
            input_paths.get("plan").unwrap(),
            &override_path.to_string_lossy().to_string()
        );
    }

    #[test]
    fn override_applies_to_an_emergent_input_port() {
        // #486 / #600: an `agent` node declares NO input ports (its
        // inputs are emergent from edges), so an override keyed on the edge's target
        // port must still attach — otherwise the operator's dummy input is silently
        // dropped on exactly those nodes.
        let pipeline = PipelineDef {
            name: "test".into(),
            version: None,
            variables: HashMap::new(),
            nodes: vec![
                make_node("up", NodeType::Agent, &["task"], &["code"]),
                // `impl` declares no inputs — the `code` input is emergent.
                make_node("impl", NodeType::Agent, &[], &["out"]),
            ],
            edges: vec![make_edge("up", "code", "impl", "code")],
            loops: Vec::new(),
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        };
        let run_state = empty_run_state();
        let tmp = tempfile::tempdir().unwrap();
        let artifacts_dir = tmp.path().join("artifacts");
        std::fs::create_dir_all(&artifacts_dir).unwrap();
        let override_path = tmp.path().join("dummy.md");
        std::fs::write(&override_path, "# dummy code").unwrap();
        let mut overrides = HashMap::new();
        overrides.insert("code".to_string(), override_path.clone());

        let node = pipeline.nodes.iter().find(|n| n.id == "impl").unwrap();
        let params = StartNodeParams {
            run_id: "run-1",
            node_id: "impl",
            iter: 1,
            overrides: Some(overrides),
            pipeline: &pipeline,
            run_state: &run_state,
            artifacts_dir: &artifacts_dir,
            worktree_dir: tmp.path(),
            repo_root: tmp.path(),
            pipeline_path: &tmp.path().join("pipeline.yaml"),
            resolved_vars: &HashMap::new(),
            daemon_port: 5172,
            runner: test_runner(),
            attempt: 1,
            agent: on_claude(),
            skills: &NoSkills,
            inject_hook: false,
            extension: Default::default(),
            declared_layers: Default::default(),
        };
        let input_paths = resolve_inputs(&params, node);
        assert_eq!(
            input_paths.get("code").unwrap(),
            &override_path.to_string_lossy().to_string(),
            "override attaches to the emergent `code` port"
        );
    }

    #[test]
    fn write_skip_outputs_deposits_empty_declared_and_edge_ports() {
        let pipeline = PipelineDef {
            name: "test".into(),
            version: None,
            variables: HashMap::new(),
            nodes: vec![
                make_node("skipme", NodeType::Agent, &["task"], &["decl_out"]),
                make_node("down", NodeType::Agent, &["edge_out"], &["z"]),
            ],
            edges: vec![make_edge("skipme", "edge_out", "down", "edge_out")],
            loops: Vec::new(),
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        };
        let tmp = tempfile::tempdir().unwrap();
        let artifacts_dir = tmp.path().join("artifacts");
        std::fs::create_dir_all(&artifacts_dir).unwrap();

        let ports = write_skip_outputs(&pipeline, "skipme", 1, &HashMap::new(), &artifacts_dir)
            .expect("write ok");
        assert!(ports.contains(&"decl_out".to_string()));
        assert!(ports.contains(&"edge_out".to_string()));
        for port in ["decl_out", "edge_out"] {
            let p = blackboard::artifact_path(&artifacts_dir, "skipme", 1, port);
            assert!(p.exists(), "empty artifact written for port {port}");
            assert_eq!(std::fs::read_to_string(&p).unwrap(), "");
        }
    }

    /// CORE-681: a skip nobody asked for never writes over a file, nor beside one.
    #[test]
    fn write_missing_skip_outputs_leaves_every_file_that_is_there() {
        let tmp = tempfile::tempdir().unwrap();
        let yaml = "name: p\nnodes:\n  - id: start\n    name: Start\n    type: start\n    outputs:\n      - name: user_prompt\n  - id: lint\n    name: lint\n    type: agent\n    isolated_worktree: false\n    outputs:\n      - name: notes\n      - name: shots\n        type: files\n      - name: spare\n  - id: end\n    name: End\n    type: end\n    inputs:\n      - name: result\nedges:\n  - source: {node: start, port: user_prompt}\n    target: {node: lint, port: brief}\n  - source: {node: lint, port: notes}\n    target: {node: end, port: result}\n";
        let pipeline = pdo_pipeline::domain::pipeline::parse_pipeline(yaml)
            .unwrap()
            .pipeline;
        let lap = tmp.path().join("lint/iter-1");
        std::fs::create_dir_all(lap.join("notes")).unwrap();
        std::fs::create_dir_all(lap.join("shots")).unwrap();
        std::fs::write(lap.join("notes/output.md"), "lap 1").unwrap();
        std::fs::write(lap.join("shots/a.png"), "png").unwrap();

        write_missing_skip_outputs(&pipeline, "lint", 1, tmp.path()).unwrap();

        let read = |f: &str| std::fs::read_to_string(lap.join(f)).ok();
        assert_eq!(read("notes/output.md").as_deref(), Some("lap 1"));
        assert_eq!(read("shots/a.png").as_deref(), Some("png"));
        assert_eq!(
            read("shots/output.md"),
            None,
            "nothing beside the lap's own files"
        );
        assert_eq!(
            read("spare/output.md").as_deref(),
            Some(""),
            "no file: the empty one"
        );
    }

    #[test]
    fn write_skip_outputs_writes_nothing_for_a_live_artifact() {
        let mut node = make_node("skipme", NodeType::Agent, &["task"], &["report"]);
        node.live_artifacts
            .push(pdo_pipeline::domain::pipeline::LiveArtifact {
                name: "preview".into(),
                port_type: pdo_pipeline::domain::pipeline::PortType::Markdown,
                instructions: None,
                frontmatter: None,
            });
        let pipeline = PipelineDef {
            name: "test".into(),
            version: None,
            variables: HashMap::new(),
            nodes: vec![node],
            edges: vec![],
            loops: Vec::new(),
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        };
        let tmp = tempfile::tempdir().unwrap();
        let artifacts_dir = tmp.path().join("artifacts");
        std::fs::create_dir_all(&artifacts_dir).unwrap();
        // An override naming the live artifact is not a port to force.
        let mut overrides = HashMap::new();
        overrides.insert("preview".to_string(), "forced".to_string());

        let ports =
            write_skip_outputs(&pipeline, "skipme", 1, &overrides, &artifacts_dir).expect("ok");
        assert_eq!(ports, vec!["report".to_string()]);
        assert!(blackboard::artifact_path(&artifacts_dir, "skipme", 1, "report").exists());
        assert!(!blackboard::port_dir(&artifacts_dir, "skipme", 1, "preview").exists());
        assert!(!blackboard::live_dir(&artifacts_dir, "skipme", 1).exists());
    }

    #[test]
    fn write_skip_outputs_uses_override_content_and_a_default_port() {
        let pipeline = PipelineDef {
            name: "test".into(),
            version: None,
            variables: HashMap::new(),
            nodes: vec![make_node("lonely", NodeType::Agent, &["task"], &[])],
            edges: vec![],
            loops: Vec::new(),
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        };
        let tmp = tempfile::tempdir().unwrap();
        let artifacts_dir = tmp.path().join("artifacts");
        std::fs::create_dir_all(&artifacts_dir).unwrap();
        let mut overrides = HashMap::new();
        overrides.insert("output".to_string(), "provided".to_string());

        let ports =
            write_skip_outputs(&pipeline, "lonely", 1, &overrides, &artifacts_dir).expect("ok");
        assert_eq!(ports, vec!["output".to_string()]);
        let p = blackboard::artifact_path(&artifacts_dir, "lonely", 1, "output");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "provided");
    }

    #[test]
    fn start_node_resolves_task_port_from_input_artifact() {
        let pipeline = PipelineDef {
            name: "test".into(),
            version: None,
            variables: HashMap::new(),
            nodes: vec![make_node("entry", NodeType::Agent, &["task"], &["out"])],
            edges: vec![],
            loops: Vec::new(),
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        };

        let run_state = empty_run_state();
        let tmp = tempfile::tempdir().unwrap();
        let artifacts_dir = tmp.path().join("artifacts");
        std::fs::create_dir_all(&artifacts_dir).unwrap();

        let node = pipeline.nodes.iter().find(|n| n.id == "entry").unwrap();
        let params = StartNodeParams {
            run_id: "run-1",
            node_id: "entry",
            iter: 1,
            overrides: None,
            pipeline: &pipeline,
            run_state: &run_state,
            artifacts_dir: &artifacts_dir,
            worktree_dir: tmp.path(),
            repo_root: tmp.path(),
            pipeline_path: &tmp.path().join("pipeline.yaml"),
            resolved_vars: &HashMap::new(),
            daemon_port: 5172,
            runner: test_runner(),
            attempt: 1,
            agent: on_claude(),
            skills: &NoSkills,
            inject_hook: false,
            extension: Default::default(),
            declared_layers: Default::default(),
        };

        let input_paths = resolve_inputs(&params, node);
        let expected = blackboard::input_path(&artifacts_dir);
        assert_eq!(
            input_paths.get("task").unwrap(),
            &expected.to_string_lossy().to_string()
        );
    }

    #[test]
    fn start_node_resolves_fan_in_inputs() {
        let pipeline = PipelineDef {
            name: "test".into(),
            version: None,
            variables: HashMap::new(),
            nodes: vec![
                make_node("planner", NodeType::Agent, &["task"], &["plan"]),
                make_node("researcher", NodeType::Agent, &["task"], &["research"]),
                make_node(
                    "implementer",
                    NodeType::Agent,
                    &["plan", "research"],
                    &["summary"],
                ),
            ],
            edges: vec![
                make_edge("planner", "plan", "implementer", "plan"),
                make_edge("researcher", "research", "implementer", "research"),
            ],
            loops: Vec::new(),
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        };

        let mut run_state = empty_run_state();
        run_state
            .nodes
            .insert("planner".into(), completed_node("planner", 1));
        run_state
            .nodes
            .insert("researcher".into(), completed_node("researcher", 1));

        let tmp = tempfile::tempdir().unwrap();
        let artifacts_dir = tmp.path().join("artifacts");
        std::fs::create_dir_all(&artifacts_dir).unwrap();

        let node = pipeline
            .nodes
            .iter()
            .find(|n| n.id == "implementer")
            .unwrap();
        let params = StartNodeParams {
            run_id: "run-1",
            node_id: "implementer",
            iter: 1,
            overrides: None,
            pipeline: &pipeline,
            run_state: &run_state,
            artifacts_dir: &artifacts_dir,
            worktree_dir: tmp.path(),
            repo_root: tmp.path(),
            pipeline_path: &tmp.path().join("pipeline.yaml"),
            resolved_vars: &HashMap::new(),
            daemon_port: 5172,
            runner: test_runner(),
            attempt: 1,
            agent: on_claude(),
            skills: &NoSkills,
            inject_hook: false,
            extension: Default::default(),
            declared_layers: Default::default(),
        };

        let input_paths = resolve_inputs(&params, node);
        assert!(input_paths.contains_key("plan"));
        assert!(input_paths.contains_key("research"));
    }

    fn completed_node_iters(id: &str, iters: &[(i64, NodeStatus)]) -> NodeState {
        let (head_iter, head_status) = iters.last().cloned().unwrap_or((1, NodeStatus::Pending));
        NodeState {
            missing_skills: Vec::new(),
            skipped_skills: Vec::new(),
            declared_env: Vec::new(),
            agent: None,
            skills: None,
            isolated_worktree: None,
            harness: None,
            cost: None,
            node_id: id.into(),
            status: head_status,
            iter: head_iter,
            started_at: Some("t0".into()),
            completed_at: None,
            failure_reason: None,
            skip_reason: None,
            pruned: false,
            iterations: iters
                .iter()
                .map(|(iter, status)| IterationInfo {
                    iter: *iter,
                    status: status.clone(),
                    started_at: Some("t0".into()),
                    completed_at: None,
                    interactive: false,
                    completion_released: false,
                    waited_ms: 0,
                    open_wait_since: None,
                    awaiting: None,
                })
                .collect(),
            frontmatter_retries: 0,
            frontmatter_violations: Vec::new(),
            missing_outputs: Vec::new(),
            delivery: None,
            awaiting: None,
            set_aside: false,
        }
    }

    #[test]
    fn start_node_resolves_repeated_port_via_projection() {
        // A `repeated` edge resolves to concrete completed-iteration paths, NOT a
        // raw `iter-*` glob; `repeated` is read off the EDGE, and a failed iter is
        // quarantined even when its files are on disk.
        let pipeline = PipelineDef {
            name: "test".into(),
            version: None,
            variables: HashMap::new(),
            nodes: vec![
                make_node("reviewer", NodeType::Agent, &["task"], &["review"]),
                make_node_with_repeated_input("implementer", "reviews"),
            ],
            edges: vec![EdgeDef {
                repeated: true,
                ..make_edge("reviewer", "review", "implementer", "reviews")
            }],
            loops: Vec::new(),
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        };

        let mut run_state = empty_run_state();
        run_state.nodes.insert(
            "reviewer".into(),
            completed_node_iters(
                "reviewer",
                &[
                    (1, NodeStatus::Completed),
                    (2, NodeStatus::Failed),
                    (3, NodeStatus::Completed),
                ],
            ),
        );
        let tmp = tempfile::tempdir().unwrap();
        let artifacts_dir = tmp.path().join("artifacts");
        std::fs::create_dir_all(&artifacts_dir).unwrap();

        let node = pipeline
            .nodes
            .iter()
            .find(|n| n.id == "implementer")
            .unwrap();
        let params = StartNodeParams {
            run_id: "run-1",
            node_id: "implementer",
            iter: 1,
            overrides: None,
            pipeline: &pipeline,
            run_state: &run_state,
            artifacts_dir: &artifacts_dir,
            worktree_dir: tmp.path(),
            repo_root: tmp.path(),
            pipeline_path: &tmp.path().join("pipeline.yaml"),
            resolved_vars: &HashMap::new(),
            daemon_port: 5172,
            runner: test_runner(),
            attempt: 1,
            agent: on_claude(),
            skills: &NoSkills,
            inject_hook: false,
            extension: Default::default(),
            declared_layers: Default::default(),
        };

        let input_paths = resolve_inputs(&params, node);
        let reviews_path = input_paths.get("reviews").unwrap();
        assert!(
            !reviews_path.contains("iter-*"),
            "no raw glob: {reviews_path}"
        );
        assert!(reviews_path.contains("iter-1/review/output.md"));
        assert!(reviews_path.contains("iter-3/review/output.md"));
        assert!(
            !reviews_path.contains("iter-2"),
            "failed iter-2 is quarantined: {reviews_path}"
        );
        assert_eq!(reviews_path.lines().count(), 2);
    }

    #[test]
    fn start_node_uses_latest_iter_for_upstream() {
        let pipeline = PipelineDef {
            name: "test".into(),
            version: None,
            variables: HashMap::new(),
            nodes: vec![
                make_node("reviewer", NodeType::Agent, &["task"], &["review"]),
                make_node("implementer", NodeType::Agent, &["review"], &["summary"]),
            ],
            edges: vec![make_edge("reviewer", "review", "implementer", "review")],
            loops: Vec::new(),
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        };

        let mut run_state = empty_run_state();
        run_state
            .nodes
            .insert("reviewer".into(), completed_node("reviewer", 3));

        let tmp = tempfile::tempdir().unwrap();
        let artifacts_dir = tmp.path().join("artifacts");
        std::fs::create_dir_all(&artifacts_dir).unwrap();

        let node = pipeline
            .nodes
            .iter()
            .find(|n| n.id == "implementer")
            .unwrap();
        let params = StartNodeParams {
            run_id: "run-1",
            node_id: "implementer",
            iter: 1,
            overrides: None,
            pipeline: &pipeline,
            run_state: &run_state,
            artifacts_dir: &artifacts_dir,
            worktree_dir: tmp.path(),
            repo_root: tmp.path(),
            pipeline_path: &tmp.path().join("pipeline.yaml"),
            resolved_vars: &HashMap::new(),
            daemon_port: 5172,
            runner: test_runner(),
            attempt: 1,
            agent: on_claude(),
            skills: &NoSkills,
            inject_hook: false,
            extension: Default::default(),
            declared_layers: Default::default(),
        };

        let input_paths = resolve_inputs(&params, node);
        let review_path = input_paths.get("review").unwrap();
        assert!(
            review_path.contains("iter-3"),
            "should resolve to iter-3 (latest), got: {review_path}"
        );
    }

    #[test]
    fn resolve_inputs_reads_latest_completed_not_failed_iter() {
        // A non-repeated cross-iteration edge whose source failed at iter-1 then
        // completed at iter-2 must record iter-2 — never the failed iter-1, and
        // never the consumer's positional iter.
        let pipeline = PipelineDef {
            name: "test".into(),
            version: None,
            variables: HashMap::new(),
            nodes: vec![
                make_node("reviewer", NodeType::Agent, &["task"], &["review"]),
                make_node("implementer", NodeType::Agent, &["review"], &["summary"]),
            ],
            edges: vec![make_edge("reviewer", "review", "implementer", "review")],
            loops: Vec::new(),
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        };

        let mut run_state = empty_run_state();
        run_state.nodes.insert(
            "reviewer".into(),
            completed_node_iters(
                "reviewer",
                &[(1, NodeStatus::Failed), (2, NodeStatus::Completed)],
            ),
        );

        let tmp = tempfile::tempdir().unwrap();
        let artifacts_dir = tmp.path().join("artifacts");
        std::fs::create_dir_all(&artifacts_dir).unwrap();

        let node = pipeline
            .nodes
            .iter()
            .find(|n| n.id == "implementer")
            .unwrap();
        let params = StartNodeParams {
            run_id: "run-1",
            node_id: "implementer",
            iter: 1,
            overrides: None,
            pipeline: &pipeline,
            run_state: &run_state,
            artifacts_dir: &artifacts_dir,
            worktree_dir: tmp.path(),
            repo_root: tmp.path(),
            pipeline_path: &tmp.path().join("pipeline.yaml"),
            resolved_vars: &HashMap::new(),
            daemon_port: 5172,
            runner: test_runner(),
            attempt: 1,
            agent: on_claude(),
            skills: &NoSkills,
            inject_hook: false,
            extension: Default::default(),
            declared_layers: Default::default(),
        };

        let input_paths = resolve_inputs(&params, node);
        let review_path = input_paths.get("review").unwrap();
        assert!(
            review_path.contains("iter-2/review/output.md"),
            "resolves to the latest-completed iter-2, got: {review_path}"
        );
        assert!(
            !review_path.contains("iter-1"),
            "the failed iter-1 is quarantined, got: {review_path}"
        );
    }

    #[test]
    fn stop_node_emits_node_stopped_event() {
        let params = StopNodeParams {
            run_id: "run-1",
            node_id: "worker",
            iter: 1,
            reason: STOPPED_BY_USER,
        };

        let result = stop_node(&params);
        assert_eq!(result.outcome, PrimitiveOutcome::Executed);
        assert_eq!(result.events.len(), 1);

        let event = &result.events[0];
        assert_eq!(event.kind, EventKind::NodeStopped);
        assert_eq!(event.node_id.as_deref(), Some("worker"));
        assert_eq!(event.iter, Some(1));

        let payload = event.payload.as_ref().unwrap();
        assert_eq!(payload["reason"], "stopped_by_user");
    }

    #[test]
    fn stop_node_does_not_trigger_scheduler() {
        let params = StopNodeParams {
            run_id: "run-1",
            node_id: "worker",
            iter: 1,
            reason: STOPPED_BY_USER,
        };

        let result = stop_node(&params);
        assert_eq!(result.outcome, PrimitiveOutcome::Executed);
        for event in &result.events {
            assert_ne!(event.kind, EventKind::RunCompleted);
            assert_ne!(event.kind, EventKind::RunFailed);
        }
    }

    #[test]
    fn invalidate_nodes_resets_to_pending_and_deletes_artifacts() {
        let tmp = tempfile::tempdir().unwrap();
        let artifacts_dir = tmp.path().join("artifacts");

        let node_a_dir = artifacts_dir.join("node-a").join("iter-1").join("out");
        std::fs::create_dir_all(&node_a_dir).unwrap();
        std::fs::write(node_a_dir.join("output.md"), "# Output A").unwrap();

        let node_b_dir = artifacts_dir.join("node-b").join("iter-1").join("out");
        std::fs::create_dir_all(&node_b_dir).unwrap();
        std::fs::write(node_b_dir.join("output.md"), "# Output B").unwrap();

        let params = InvalidateNodesParams {
            run_id: "run-1",
            node_ids: &["node-a".to_string(), "node-b".to_string()],
            artifacts_dir: &artifacts_dir,
            keep_artifacts: &[],
            lap: None,
            collections: &[],
        };

        let result = invalidate_nodes(&params);
        assert_eq!(result.outcome, PrimitiveOutcome::Executed);
        assert_eq!(result.events.len(), 2);

        for event in &result.events {
            assert_eq!(event.kind, EventKind::NodeInvalidated);
        }

        assert!(!artifacts_dir.join("node-a").exists());
        assert!(!artifacts_dir.join("node-b").exists());
        assert_eq!(result.deleted.len(), 2);
    }

    #[test]
    fn invalidate_nodes_keeps_the_files_it_is_told_to_keep() {
        let tmp = tempfile::tempdir().unwrap();
        let artifacts_dir = tmp.path().join("artifacts");
        for node in ["member", "after"] {
            let dir = artifacts_dir.join(node).join("iter-1").join("out");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("output.md"), node).unwrap();
        }

        let result = invalidate_nodes(&InvalidateNodesParams {
            run_id: "run-1",
            node_ids: &["member".to_string(), "after".to_string()],
            artifacts_dir: &artifacts_dir,
            keep_artifacts: &["member".to_string()],
            lap: None,
            collections: &[],
        });

        assert_eq!(result.events.len(), 2, "both are still reset");
        assert_eq!(
            std::fs::read_to_string(artifacts_dir.join("member/iter-1/out/output.md")).unwrap(),
            "member"
        );
        assert!(!artifacts_dir.join("after").exists());
        assert_eq!(result.deleted, vec![artifacts_dir.join("after")]);
    }

    #[test]
    fn invalidate_nodes_names_a_replayed_collection_on_its_entry_only() {
        let tmp = tempfile::tempdir().unwrap();
        let result = invalidate_nodes(&InvalidateNodesParams {
            run_id: "run-1",
            node_ids: &["sum".to_string(), "work".to_string()],
            artifacts_dir: tmp.path(),
            keep_artifacts: &[],
            lap: None,
            collections: &[ReplayedCollection {
                region_id: "fan".into(),
                entry: "work".into(),
            }],
        });

        let payloads: Vec<_> = result.events.iter().map(|e| e.payload.clone()).collect();
        assert_eq!(
            payloads,
            [
                Some(serde_json::json!({ "reason": "invalidated" })),
                Some(serde_json::json!({ "reason": "invalidated", "collection": "fan" })),
            ]
        );
    }

    #[test]
    fn invalidate_nodes_from_a_lap_deletes_that_lap_and_the_later_ones() {
        let tmp = tempfile::tempdir().unwrap();
        let artifacts = tmp.path();
        for dir in [
            "check/iter-1",
            "check/iter-2",
            "check/iter-10",
            "end/iter-1",
        ] {
            std::fs::create_dir_all(artifacts.join(dir)).unwrap();
        }
        let lap = LapReset {
            scope: LapScope::From(2),
            members: vec!["build".into(), "check".into()],
        };

        let result = invalidate_nodes(&InvalidateNodesParams {
            run_id: "run-1",
            node_ids: &["build".to_string(), "check".to_string(), "end".to_string()],
            artifacts_dir: artifacts,
            keep_artifacts: &[],
            lap: Some(&lap),
            collections: &[],
        });

        let from_lap =
            |event: &event::Event| event.payload.as_ref().unwrap().get("from_lap").cloned();
        let two = Some(serde_json::json!(2));
        assert_eq!(
            result.events.iter().map(from_lap).collect::<Vec<_>>(),
            [two.clone(), two, None]
        );
        assert!(artifacts.join("check/iter-1").exists());
        assert!(!artifacts.join("check/iter-2").exists());
        assert!(!artifacts.join("check/iter-10").exists());
        assert!(!artifacts.join("end").exists(), "outside the loop: whole");
    }

    #[test]
    fn invalidate_nodes_of_an_item_keeps_its_item_file_and_the_other_items() {
        let tmp = tempfile::tempdir().unwrap();
        let artifacts = tmp.path();
        for item in [1, 2, 10] {
            let folder = artifacts.join(format!("work/iter-{item}"));
            std::fs::create_dir_all(folder.join("out")).unwrap();
            for file in ["_item.md", "stray.txt", "out/output.md"] {
                std::fs::write(folder.join(file), file).unwrap();
            }
        }
        std::fs::create_dir_all(artifacts.join("sum/iter-1")).unwrap();
        let lap = LapReset {
            scope: LapScope::Only(1),
            members: vec!["work".into()],
        };

        let result = invalidate_nodes(&InvalidateNodesParams {
            run_id: "run-1",
            node_ids: &["work".to_string(), "sum".to_string()],
            artifacts_dir: artifacts,
            keep_artifacts: &[],
            lap: Some(&lap),
            collections: &[],
        });

        let payloads: Vec<_> = result.events.iter().map(|e| e.payload.clone()).collect();
        assert_eq!(
            payloads,
            [
                Some(serde_json::json!({ "reason": "invalidated", "lap": 1 })),
                Some(serde_json::json!({ "reason": "invalidated" })),
            ]
        );
        assert_eq!(
            result.deleted,
            [
                artifacts.join("work/iter-1/out"),
                artifacts.join("work/iter-1/stray.txt"),
                artifacts.join("sum"),
            ]
        );
        assert!(artifacts.join("work/iter-1/_item.md").exists());
        for item in [2, 10] {
            assert!(artifacts
                .join(format!("work/iter-{item}/out/output.md"))
                .exists());
        }
        let left = reset_paths(artifacts, "work", Some(LapScope::Only(1)));
        assert!(left.is_empty(), "nothing left to lose: {left:?}");
    }

    #[test]
    fn invalidate_nodes_empty_list_is_noop() {
        let tmp = tempfile::tempdir().unwrap();
        let artifacts_dir = tmp.path().join("artifacts");
        std::fs::create_dir_all(&artifacts_dir).unwrap();

        let params = InvalidateNodesParams {
            run_id: "run-1",
            node_ids: &[],
            artifacts_dir: &artifacts_dir,
            keep_artifacts: &[],
            lap: None,
            collections: &[],
        };

        let result = invalidate_nodes(&params);
        assert_eq!(result.outcome, PrimitiveOutcome::Executed);
        assert!(result.events.is_empty());
        assert!(result.deleted.is_empty());
    }

    #[test]
    fn invalidate_already_pending_node_still_emits_stale() {
        let tmp = tempfile::tempdir().unwrap();
        let artifacts_dir = tmp.path().join("artifacts");
        std::fs::create_dir_all(&artifacts_dir).unwrap();

        let params = InvalidateNodesParams {
            run_id: "run-1",
            node_ids: &["clean-node".to_string()],
            artifacts_dir: &artifacts_dir,
            keep_artifacts: &[],
            lap: None,
            collections: &[],
        };

        let result = invalidate_nodes(&params);
        assert_eq!(result.outcome, PrimitiveOutcome::Executed);
        assert_eq!(result.events.len(), 1);
        assert_eq!(result.events[0].kind, EventKind::NodeInvalidated);
        assert!(result.deleted.is_empty());
    }

    #[test]
    fn inject_outputs_writes_files_to_port_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let artifacts_dir = tmp.path().join("artifacts");
        std::fs::create_dir_all(&artifacts_dir).unwrap();

        let mut artifacts = HashMap::new();
        artifacts.insert(
            "review".to_string(),
            "---\nverdict: PASS\n---\n\nLooks good.".to_string(),
        );
        artifacts.insert("summary".to_string(), "# Summary\nAll done.".to_string());

        let params = InjectOutputsParams {
            node_id: "reviewer",
            iter: 2,
            artifacts: &artifacts,
            artifacts_dir: &artifacts_dir,
        };

        let result = inject_outputs(&params);
        assert_eq!(result.outcome, PrimitiveOutcome::Executed);
        assert_eq!(result.written_paths.len(), 2);

        let review_path = blackboard::artifact_path(&artifacts_dir, "reviewer", 2, "review");
        assert!(review_path.exists());
        let content = std::fs::read_to_string(&review_path).unwrap();
        assert!(content.contains("verdict: PASS"));

        let summary_path = blackboard::artifact_path(&artifacts_dir, "reviewer", 2, "summary");
        assert!(summary_path.exists());
        let content = std::fs::read_to_string(&summary_path).unwrap();
        assert!(content.contains("All done"));
    }

    #[test]
    fn inject_outputs_empty_artifacts_is_noop() {
        let tmp = tempfile::tempdir().unwrap();
        let artifacts_dir = tmp.path().join("artifacts");
        std::fs::create_dir_all(&artifacts_dir).unwrap();

        let artifacts = HashMap::new();

        let params = InjectOutputsParams {
            node_id: "reviewer",
            iter: 1,
            artifacts: &artifacts,
            artifacts_dir: &artifacts_dir,
        };

        let result = inject_outputs(&params);
        assert_eq!(result.outcome, PrimitiveOutcome::Executed);
        assert!(result.written_paths.is_empty());
    }

    #[test]
    fn inject_outputs_overwrites_existing_artifact() {
        let tmp = tempfile::tempdir().unwrap();
        let artifacts_dir = tmp.path().join("artifacts");

        let port_dir = artifacts_dir.join("worker").join("iter-1").join("out");
        std::fs::create_dir_all(&port_dir).unwrap();
        std::fs::write(port_dir.join("output.md"), "old content").unwrap();

        let mut artifacts = HashMap::new();
        artifacts.insert("out".to_string(), "new content".to_string());

        let params = InjectOutputsParams {
            node_id: "worker",
            iter: 1,
            artifacts: &artifacts,
            artifacts_dir: &artifacts_dir,
        };

        let result = inject_outputs(&params);
        assert_eq!(result.outcome, PrimitiveOutcome::Executed);

        let content = std::fs::read_to_string(blackboard::artifact_path(
            &artifacts_dir,
            "worker",
            1,
            "out",
        ))
        .unwrap();
        assert_eq!(content, "new content");
    }

    #[test]
    fn double_start_returns_already_done() {
        let pipeline = PipelineDef {
            name: "test".into(),
            version: None,
            variables: HashMap::new(),
            nodes: vec![make_node("worker", NodeType::Agent, &["task"], &["out"])],
            edges: vec![],
            loops: Vec::new(),
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        };

        let mut run_state = empty_run_state();
        run_state
            .nodes
            .insert("worker".into(), completed_node("worker", 1));

        let tmp = tempfile::tempdir().unwrap();
        let params = StartNodeParams {
            run_id: "run-1",
            node_id: "worker",
            iter: 1,
            overrides: None,
            pipeline: &pipeline,
            run_state: &run_state,
            artifacts_dir: &tmp.path().join("artifacts"),
            worktree_dir: tmp.path(),
            repo_root: tmp.path(),
            pipeline_path: &tmp.path().join("pipeline.yaml"),
            resolved_vars: &HashMap::new(),
            daemon_port: 5172,
            runner: test_runner(),
            attempt: 1,
            agent: on_claude(),
            skills: &NoSkills,
            inject_hook: false,
            extension: Default::default(),
            declared_layers: Default::default(),
        };

        let result = start_node(&params);
        assert_eq!(result.outcome, PrimitiveOutcome::AlreadyDone);
    }

    #[test]
    fn start_node_pending_status_allows_start() {
        let mut run_state = empty_run_state();
        run_state
            .nodes
            .insert("worker".into(), pending_node("worker"));

        let result = has_node_started_event(&run_state, "worker", 1);
        assert!(!result, "pending node should be startable");
    }
}
