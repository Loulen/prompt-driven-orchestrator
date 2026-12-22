//! A pipeline edit landing on a Run in flight (ADR-0007): what it may not
//! touch. A node that ran stays, a node with a live session keeps its type, a
//! loop's bound never drops below the lap it is on, and a region in flight
//! keeps its members. The Run hands over its progress; the rules live here.

use std::collections::{HashMap, HashSet};

use super::loops::{resolve_node_max_iter, resolve_region_max_iter};
use super::pipeline::{LoopKind, LoopRegion, NodeDef, NodeType, PipelineDef};

/// Where one node of the Run stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeProgress {
    Pending,
    Waiting,
    Running,
    Completed,
    Skipped,
    Failed,
    AwaitingUser,
    Stopped,
    Stale,
    Interrupted,
}

impl NodeProgress {
    /// The status as a refusal names it.
    pub fn as_str(&self) -> &'static str {
        match self {
            NodeProgress::Pending => "pending",
            NodeProgress::Waiting => "waiting",
            NodeProgress::Running => "running",
            NodeProgress::Completed => "completed",
            NodeProgress::Skipped => "skipped",
            NodeProgress::Failed => "failed",
            NodeProgress::AwaitingUser => "awaiting_user",
            NodeProgress::Stopped => "stopped",
            NodeProgress::Stale => "stale",
            NodeProgress::Interrupted => "interrupted",
        }
    }
}

/// The lap a loop (a region, or a legacy `type: loop` node) is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoopLap {
    pub current_iter: i64,
    pub done: bool,
}

/// What the rules read of the Run: each node it has seen, each loop's lap.
#[derive(Debug, Clone, Default)]
pub struct RunProgress {
    pub nodes: HashMap<String, NodeProgress>,
    pub laps: HashMap<String, LoopLap>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MutationRejection {
    pub node_id: String,
    pub reason: String,
}

pub fn validate_run_mutation(
    old: &PipelineDef,
    new: &PipelineDef,
    run: &RunProgress,
) -> Vec<MutationRejection> {
    let mut rejections = Vec::new();

    let new_node_ids: HashSet<&str> = new.nodes.iter().map(|n| n.id.as_str()).collect();

    for old_node in &old.nodes {
        if new_node_ids.contains(old_node.id.as_str()) {
            continue;
        }
        let status = run
            .nodes
            .get(&old_node.id)
            .unwrap_or(&NodeProgress::Pending);

        if *status != NodeProgress::Pending {
            let status_str = status.as_str();
            rejections.push(MutationRejection {
                node_id: old_node.id.clone(),
                reason: format!(
                    "cannot delete node '{}': status is '{}', must be 'pending'",
                    old_node.id, status_str
                ),
            });
        }
    }

    // A node with a live session is immutable, including its type (ADR-0007
    // amended, #211/#206): the session was spawned from the live pipeline while
    // `pdo complete` replays the run snapshot — a mid-session type swap
    // desyncs the two and breaks completion. A node not yet spawned (pending or
    // throttled `waiting`) will be spawned from the live pipeline, so its type
    // is freely editable.
    let old_nodes_by_id: HashMap<&str, &NodeDef> =
        old.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    for new_node in &new.nodes {
        let Some(old_node) = old_nodes_by_id.get(new_node.id.as_str()) else {
            continue;
        };
        if old_node.node_type == new_node.node_type {
            continue;
        }
        let status = run.nodes.get(&new_node.id);
        if let Some(status_str) = match status {
            Some(NodeProgress::Running) => Some("running"),
            Some(NodeProgress::AwaitingUser) => Some("awaiting_user"),
            _ => None,
        } {
            rejections.push(MutationRejection {
                node_id: new_node.id.clone(),
                reason: format!(
                    "cannot change type of node '{}': its session is live (status '{}'); \
                     a running node is immutable, including its type",
                    new_node.id, status_str
                ),
            });
        }
    }

    for new_node in &new.nodes {
        if new_node.node_type != NodeType::Loop {
            continue;
        }
        let Some(loop_state) = run.laps.get(&new_node.id) else {
            continue;
        };

        let resolved_vars: HashMap<String, serde_yaml::Value> = HashMap::new();
        let new_max = resolve_node_max_iter(new_node, &resolved_vars);

        if new_max < loop_state.current_iter {
            rejections.push(MutationRejection {
                node_id: new_node.id.clone(),
                reason: format!(
                    "cannot set max_iter={} on loop '{}': current iteration is {}",
                    new_max, new_node.id, loop_state.current_iter
                ),
            });
        }
    }

    // Live `max_iter` edit of a bounded loop region (ADR-0011 / #150, ADR-0007).
    // Editing a running region's bound IS allowed — it is the `extend_cycle` of
    // the Pipeline Manager. The only guard is the same consistency invariant the
    // legacy Loop node had: the new bound may not drop below the lap the region
    // is already on, which would strand the run mid-lap. The region runtime
    // counter is keyed by the region `id` in `loop_states`.
    let resolved_vars: HashMap<String, serde_yaml::Value> = HashMap::new();
    for region in &new.loops {
        if region.kind != LoopKind::Bounded {
            continue;
        }
        let Some(loop_state) = run.laps.get(&region.id) else {
            continue;
        };
        let new_max = resolve_region_max_iter(region, &resolved_vars);
        if new_max < loop_state.current_iter {
            rejections.push(MutationRejection {
                node_id: region.id.clone(),
                reason: format!(
                    "cannot set max_iter={} on loop '{}': current iteration is {}",
                    new_max, region.id, loop_state.current_iter
                ),
            });
        }
    }

    // Pulling a member out of an in-flight region (live lap counter, not done)
    // would desync the lap barrier: nodes already iterated as part of the lap
    // would no longer be awaited (ADR-0007 amended, #211/#206). Growing the
    // region is the safe direction (the new member joins from the next lap),
    // and membership of a region with no live counter is freely editable.
    let old_regions_by_id: HashMap<&str, &LoopRegion> =
        old.loops.iter().map(|r| (r.id.as_str(), r)).collect();
    for region in &new.loops {
        let Some(old_region) = old_regions_by_id.get(region.id.as_str()) else {
            continue;
        };
        let Some(loop_state) = run.laps.get(&region.id).filter(|ls| !ls.done) else {
            continue;
        };
        let new_members: HashSet<&str> = region.members.iter().map(|m| m.as_str()).collect();
        let removed: Vec<&str> = old_region
            .members
            .iter()
            .map(|m| m.as_str())
            .filter(|m| !new_members.contains(m))
            .collect();
        if !removed.is_empty() {
            rejections.push(MutationRejection {
                node_id: region.id.clone(),
                reason: format!(
                    "cannot remove member(s) [{}] from loop region '{}': the region is in flight \
                     (lap {}); removing a member mid-lap would desync the lap barrier",
                    removed.join(", "),
                    region.id,
                    loop_state.current_iter
                ),
            });
        }
    }

    rejections
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::pipeline;
    use std::collections::HashMap;

    fn simple_node(id: &str, node_type: pipeline::NodeType) -> pipeline::NodeDef {
        pipeline::NodeDef {
            free_live_artifacts: false,
            live_artifacts: Vec::new(),
            skills: Vec::new(),
            isolated_worktree: None,
            id: id.to_string(),
            name: id.to_string(),
            node_type,
            inputs: vec![],
            outputs: vec![],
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

    fn loop_node(id: &str, max_iter: i64) -> pipeline::NodeDef {
        pipeline::NodeDef {
            free_live_artifacts: false,
            live_artifacts: Vec::new(),
            skills: Vec::new(),
            isolated_worktree: None,
            id: id.to_string(),
            name: id.to_string(),
            node_type: pipeline::NodeType::Loop,
            inputs: vec![],
            outputs: vec![],
            interactive: false,
            view: None,
            max_iter: Some(serde_yaml::Value::Number(serde_yaml::Number::from(
                max_iter,
            ))),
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

    fn pipeline(nodes: Vec<pipeline::NodeDef>) -> pipeline::PipelineDef {
        pipeline::PipelineDef {
            name: "test".to_string(),
            version: None,
            variables: HashMap::new(),
            nodes,
            edges: vec![],
            loops: Vec::new(),
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        }
    }

    fn run_state_with_nodes(nodes: Vec<(&str, NodeProgress)>) -> RunProgress {
        RunProgress {
            nodes: nodes
                .into_iter()
                .map(|(id, status)| (id.to_string(), status))
                .collect(),
            laps: HashMap::new(),
        }
    }

    /// A Run where `a` stands at `status`; `None`: the Run does not know it yet.
    fn run_with(status: Option<NodeProgress>) -> RunProgress {
        run_state_with_nodes(status.into_iter().map(|s| ("a", s)).collect())
    }

    /// A Run whose loop or region `id` is at lap `current_iter`.
    fn run_at_lap(id: &str, current_iter: i64) -> RunProgress {
        let mut run = run_state_with_nodes(vec![]);
        run.laps.insert(
            id.to_string(),
            LoopLap {
                current_iter,
                done: false,
            },
        );
        run
    }

    /// ADR-0007: a node that ran, or runs, cannot be deleted; one with a live
    /// session cannot change type either (#211, #248). Nothing else is refused.
    #[test]
    fn what_a_node_accepts_depends_on_where_it_stands() {
        use pipeline::NodeType::{Agent, Script};
        // status, may be deleted, may change type
        let table = [
            (None, true, true),
            (Some(NodeProgress::Pending), true, true),
            (Some(NodeProgress::Running), false, false),
            (Some(NodeProgress::AwaitingUser), false, false),
            (Some(NodeProgress::Completed), false, true),
            (Some(NodeProgress::Failed), false, true),
        ];
        let accepts = |what: &str, old: Vec<_>, new: Vec<_>, status: &Option<NodeProgress>, ok| {
            let run = run_with(*status);
            let refused = validate_run_mutation(&pipeline(old), &pipeline(new), &run);
            assert_eq!(refused.is_empty(), ok, "{what}, {status:?}: {refused:?}");
            if let (false, Some(status)) = (ok, status) {
                assert_eq!((refused.len(), refused[0].node_id.as_str()), (1, "a"));
                assert!(refused[0].reason.contains(status.as_str()), "{refused:?}");
            }
        };
        for (status, delete, retype) in table {
            let node = |t| vec![simple_node("a", t)];
            accepts("delete", node(Agent), vec![], &status, delete);
            accepts(
                "agent to script",
                node(Agent),
                node(Script),
                &status,
                retype,
            );
            accepts(
                "script to agent",
                node(Script),
                node(Agent),
                &status,
                retype,
            );
        }
    }

    /// The bound of a legacy loop node and of a region follow one rule: never
    /// below the lap the Run is at.
    #[test]
    fn a_bound_never_drops_below_the_current_lap() {
        let node = |max| pipeline(vec![loop_node("l", max)]);
        let area = |max| pipeline_with_region(region("l", max));
        let idle = run_state_with_nodes(vec![]);
        let at_3 = run_at_lap("l", 3);
        for make in [&node as &dyn Fn(i64) -> _, &area] {
            for (max, run, ok) in [
                (10, &at_3, true),
                (3, &at_3, true),
                (2, &at_3, false),
                (1, &idle, true),
            ] {
                let refused = validate_run_mutation(&make(5), &make(max), run);
                assert_eq!(refused.is_empty(), ok, "max_iter {max}: {refused:?}");
                if !ok {
                    assert_eq!((refused.len(), refused[0].node_id.as_str()), (1, "l"));
                    assert!(refused[0].reason.contains("max_iter=2"));
                    assert!(refused[0].reason.contains("current iteration is 3"));
                }
            }
        }
    }

    #[test]
    fn allows_adding_nodes_and_edges() {
        let old = pipeline(vec![simple_node("a", pipeline::NodeType::Agent)]);
        let mut new = pipeline(vec![
            simple_node("a", pipeline::NodeType::Agent),
            simple_node("b", pipeline::NodeType::Agent),
        ]);
        new.edges.push(pipeline::EdgeDef {
            source: pipeline::EdgeSource::single("a", "out"),
            target: pipeline::EdgeEndpoint {
                node: "b".into(),
                port: "in".into(),
            },
            ..Default::default()
        });
        let rs = run_state_with_nodes(vec![("a", NodeProgress::Running)]);

        let result = validate_run_mutation(&old, &new, &rs);
        assert!(result.is_empty(), "{result:?}");
    }

    #[test]
    fn multiple_rejections_reported() {
        let old = pipeline(vec![
            simple_node("a", pipeline::NodeType::Agent),
            simple_node("b", pipeline::NodeType::Agent),
            loop_node("loop-1", 5),
        ]);
        let new = pipeline(vec![loop_node("loop-1", 1)]);
        let mut rs = run_at_lap("loop-1", 3);
        rs.nodes.insert("a".into(), NodeProgress::Running);
        rs.nodes.insert("b".into(), NodeProgress::Completed);

        let result = validate_run_mutation(&old, &new, &rs);
        assert_eq!(result.len(), 3, "should report all three rejections");
    }

    fn region(id: &str, max_iter: i64) -> pipeline::LoopRegion {
        pipeline::LoopRegion {
            max_cost_usd: None,
            id: id.to_string(),
            kind: pipeline::LoopKind::Bounded,
            members: vec!["impl".to_string(), "rev".to_string()],
            max_iter: Some(serde_yaml::Value::Number(serde_yaml::Number::from(
                max_iter,
            ))),
            over: None,
        }
    }

    fn pipeline_with_region(region: pipeline::LoopRegion) -> pipeline::PipelineDef {
        let mut p = pipeline(vec![
            simple_node("impl", pipeline::NodeType::Agent),
            simple_node("rev", pipeline::NodeType::Agent),
        ]);
        p.loops = vec![region];
        p
    }

    #[test]
    fn rejects_removing_member_from_in_flight_region() {
        // Extended taxonomy (#211, ADR-0007 silent case): pulling a member out
        // of a region that is mid-lap would desync the lap barrier — nodes
        // already iterated as part of the lap would no longer be awaited.
        let old = pipeline_with_region(region("review_loop", 5));
        let mut new = pipeline_with_region(region("review_loop", 5));
        new.loops[0].members = vec!["impl".to_string()]; // "rev" pulled out
        let rs = run_at_lap("review_loop", 2);
        let idle = run_state_with_nodes(vec![]);
        assert!(validate_run_mutation(&old, &new, &idle).is_empty());

        // Growing a live region is the safe direction: the new member joins the
        // lap barrier from the next lap.
        let mut grown = old.clone();
        grown.loops[0].members.push("tester".to_string());
        assert!(validate_run_mutation(&old, &grown, &rs).is_empty());

        let result = validate_run_mutation(&old, &new, &rs);
        assert_eq!(result.len(), 1, "got: {result:?}");
        assert_eq!(result[0].node_id, "review_loop");
        assert!(
            result[0].reason.contains("rev") && result[0].reason.contains("in flight"),
            "reason must name the removed member and say the region is in flight; got: {}",
            result[0].reason
        );
    }
}
