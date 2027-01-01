//! A pipeline edit landing on a Run in flight (ADR-0007): what it may not
//! touch. A node that ran stays, a node with a live session keeps its type, a
//! loop's bound never drops below the lap it is on, and a region in flight
//! keeps its members. The Run hands over its progress; the rules live here.

use std::collections::{HashMap, HashSet};

use super::loops::{resolve_node_max_iter, resolve_region_max_iter};
use super::pipeline::{limit_edge_errors, LoopKind, LoopRegion, NodeDef, NodeType, PipelineDef};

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
    /// The laps each region had played before the pass under way (a Retry of a
    /// node before the loop opens a new pass): its number of laps counts from
    /// there. Absent: none.
    pub laps_before_pass: HashMap<String, i64>,
    /// The values the Run was launched with, over the pipeline's defaults: what
    /// a `$var` number of laps reads.
    pub launch_variables: HashMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MutationRejection {
    pub node_id: String,
    pub reason: String,
}

/// The bounded regions whose number of laps the edit changes, with the new one.
pub fn changed_lap_counts(
    old: &PipelineDef,
    new: &PipelineDef,
    launch_variables: &HashMap<String, serde_yaml::Value>,
) -> Vec<(String, i64)> {
    let counts = |pipeline: &PipelineDef| -> Vec<(String, i64)> {
        let mut vars = pipeline.variable_defaults();
        vars.extend(launch_variables.clone());
        pipeline
            .loops
            .iter()
            .filter(|region| region.kind == LoopKind::Bounded)
            .map(|region| (region.id.clone(), resolve_region_max_iter(region, &vars)))
            .collect()
    };
    let before: HashMap<String, i64> = counts(old).into_iter().collect();
    counts(new)
        .into_iter()
        .filter(|(id, count)| before.get(id) != Some(count))
        .collect()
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
    // counter is keyed by the region `id` in `loop_states`. An edit that leaves
    // the number alone is never refused for it: a loop a Retry relaunched, or
    // whose cap was raised in flight, laps past its declared number (CORE-681).
    for (region_id, count) in changed_lap_counts(old, new, &run.launch_variables) {
        let Some(loop_state) = run.laps.get(&region_id) else {
            continue;
        };
        let before = run.laps_before_pass.get(&region_id).copied().unwrap_or(0);
        let last = before + count;
        if last < loop_state.current_iter {
            let counted = if before > 0 {
                format!(" (its last lap would be {last})")
            } else {
                String::new()
            };
            rejections.push(MutationRejection {
                reason: format!(
                    "cannot set max_iter={count} on loop '{region_id}'{counted}: current \
                     iteration is {}",
                    loop_state.current_iter
                ),
                node_id: region_id,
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

    // What a launch refuses, a Run in flight does not take either: it could not
    // tell which of two "limit reached" edges to follow.
    let limited = new.edges.iter().find(|e| e.limit).map(|e| &e.source.node);
    for reason in limit_edge_errors(new) {
        rejections.push(MutationRejection {
            node_id: limited.cloned().unwrap_or_default(),
            reason,
        });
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
            ..RunProgress::default()
        }
    }

    #[test]
    fn allows_deleting_pending_node() {
        let old = pipeline(vec![
            simple_node("a", pipeline::NodeType::Agent),
            simple_node("b", pipeline::NodeType::Agent),
        ]);
        let new = pipeline(vec![simple_node("a", pipeline::NodeType::Agent)]);
        let rs = run_state_with_nodes(vec![
            ("a", NodeProgress::Running),
            ("b", NodeProgress::Pending),
        ]);

        let result = validate_run_mutation(&old, &new, &rs);
        assert!(
            result.is_empty(),
            "deleting a pending node should be allowed"
        );
    }

    #[test]
    fn rejects_deleting_running_node() {
        let old = pipeline(vec![
            simple_node("a", pipeline::NodeType::Agent),
            simple_node("b", pipeline::NodeType::Agent),
        ]);
        let new = pipeline(vec![simple_node("b", pipeline::NodeType::Agent)]);
        let rs = run_state_with_nodes(vec![
            ("a", NodeProgress::Running),
            ("b", NodeProgress::Pending),
        ]);

        let result = validate_run_mutation(&old, &new, &rs);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].node_id, "a");
        assert!(result[0].reason.contains("running"));
    }

    #[test]
    fn rejects_deleting_completed_node() {
        let old = pipeline(vec![
            simple_node("a", pipeline::NodeType::Agent),
            simple_node("b", pipeline::NodeType::Agent),
        ]);
        let new = pipeline(vec![simple_node("b", pipeline::NodeType::Agent)]);
        let rs = run_state_with_nodes(vec![
            ("a", NodeProgress::Completed),
            ("b", NodeProgress::Pending),
        ]);

        let result = validate_run_mutation(&old, &new, &rs);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].node_id, "a");
        assert!(result[0].reason.contains("completed"));
    }

    #[test]
    fn rejects_deleting_failed_node() {
        let old = pipeline(vec![simple_node("a", pipeline::NodeType::Agent)]);
        let new = pipeline(vec![]);
        let rs = run_state_with_nodes(vec![("a", NodeProgress::Failed)]);

        let result = validate_run_mutation(&old, &new, &rs);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].node_id, "a");
    }

    #[test]
    fn rejects_deleting_awaiting_user_node() {
        let old = pipeline(vec![simple_node("a", pipeline::NodeType::Agent)]);
        let new = pipeline(vec![]);
        let rs = run_state_with_nodes(vec![("a", NodeProgress::AwaitingUser)]);

        let result = validate_run_mutation(&old, &new, &rs);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].node_id, "a");
    }

    #[test]
    fn rejects_a_misused_limit_reached_edge_in_the_words_of_the_launch() {
        let nodes = || {
            vec![
                simple_node("a", pipeline::NodeType::Agent),
                simple_node("b", pipeline::NodeType::Agent),
            ]
        };
        let old = pipeline(nodes());
        let mut new = pipeline(nodes());
        new.edges.push(pipeline::EdgeDef {
            source: pipeline::EdgeSource::single("a", "out"),
            target: pipeline::EdgeEndpoint {
                node: "b".into(),
                port: "in".into(),
            },
            limit: true,
            ..Default::default()
        });
        let rs = run_state_with_nodes(vec![("a", NodeProgress::Running)]);

        let result = validate_run_mutation(&old, &new, &rs);

        let reasons: Vec<String> = result.iter().map(|r| r.reason.clone()).collect();
        assert_eq!(reasons, limit_edge_errors(&new));
        assert_eq!(result[0].node_id, "a");
        assert!(reasons[0].contains("does not leave a bounded loop"));
    }

    #[test]
    fn allows_adding_new_nodes() {
        let old = pipeline(vec![simple_node("a", pipeline::NodeType::Agent)]);
        let new = pipeline(vec![
            simple_node("a", pipeline::NodeType::Agent),
            simple_node("b", pipeline::NodeType::Agent),
        ]);
        let rs = run_state_with_nodes(vec![("a", NodeProgress::Running)]);

        let result = validate_run_mutation(&old, &new, &rs);
        assert!(result.is_empty(), "adding new nodes should be allowed");
    }

    #[test]
    fn allows_adding_new_edges() {
        let old = pipeline(vec![
            simple_node("a", pipeline::NodeType::Agent),
            simple_node("b", pipeline::NodeType::Agent),
        ]);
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
            reason: None,
            when: None,
            is_else: false,
            repeated: false,
            ..Default::default()
        });
        let rs = run_state_with_nodes(vec![("a", NodeProgress::Running)]);

        let result = validate_run_mutation(&old, &new, &rs);
        assert!(result.is_empty(), "adding edges should be allowed");
    }

    #[test]
    fn allows_increasing_loop_max_iter() {
        let old = pipeline(vec![loop_node("review-loop", 5)]);
        let new = pipeline(vec![loop_node("review-loop", 10)]);
        let mut rs = run_state_with_nodes(vec![]);
        rs.laps.insert(
            "review-loop".to_string(),
            LoopLap {
                current_iter: 3,
                done: false,
            },
        );

        let result = validate_run_mutation(&old, &new, &rs);
        assert!(
            result.is_empty(),
            "increasing max_iter above current_iter should be allowed"
        );
    }

    #[test]
    fn allows_max_iter_equal_to_current_iter() {
        let old = pipeline(vec![loop_node("review-loop", 5)]);
        let new = pipeline(vec![loop_node("review-loop", 3)]);
        let mut rs = run_state_with_nodes(vec![]);
        rs.laps.insert(
            "review-loop".to_string(),
            LoopLap {
                current_iter: 3,
                done: false,
            },
        );

        let result = validate_run_mutation(&old, &new, &rs);
        assert!(
            result.is_empty(),
            "setting max_iter equal to current_iter should be allowed"
        );
    }

    #[test]
    fn rejects_max_iter_below_current_iter() {
        let old = pipeline(vec![loop_node("review-loop", 5)]);
        let new = pipeline(vec![loop_node("review-loop", 2)]);
        let mut rs = run_state_with_nodes(vec![]);
        rs.laps.insert(
            "review-loop".to_string(),
            LoopLap {
                current_iter: 3,
                done: false,
            },
        );

        let result = validate_run_mutation(&old, &new, &rs);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].node_id, "review-loop");
        assert!(result[0].reason.contains("max_iter=2"));
        assert!(result[0].reason.contains("current iteration is 3"));
    }

    #[test]
    fn loop_without_active_state_allows_any_max_iter() {
        let old = pipeline(vec![loop_node("review-loop", 5)]);
        let new = pipeline(vec![loop_node("review-loop", 1)]);
        let rs = run_state_with_nodes(vec![]);

        let result = validate_run_mutation(&old, &new, &rs);
        assert!(
            result.is_empty(),
            "loop without active state should accept any max_iter change"
        );
    }

    #[test]
    fn multiple_rejections_reported() {
        let old = pipeline(vec![
            simple_node("a", pipeline::NodeType::Agent),
            simple_node("b", pipeline::NodeType::Agent),
            loop_node("loop-1", 5),
        ]);
        let new = pipeline(vec![loop_node("loop-1", 1)]);
        let mut rs = run_state_with_nodes(vec![
            ("a", NodeProgress::Running),
            ("b", NodeProgress::Completed),
        ]);
        rs.laps.insert(
            "loop-1".to_string(),
            LoopLap {
                current_iter: 3,
                done: false,
            },
        );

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
    fn allows_increasing_region_max_iter_live() {
        // ADR-0007 (b): editing a live bounded region's max_iter is allowed — it
        // is the `extend_cycle` of the Pipeline Manager. The region runtime
        // counter is keyed by the region id (loop_states), at iter 2.
        let old = pipeline_with_region(region("review_loop", 3));
        let new = pipeline_with_region(region("review_loop", 6));
        let mut rs = run_state_with_nodes(vec![]);
        rs.laps.insert(
            "review_loop".to_string(),
            LoopLap {
                current_iter: 2,
                done: false,
            },
        );

        let result = validate_run_mutation(&old, &new, &rs);
        assert!(
            result.is_empty(),
            "extending a live region's max_iter must be allowed"
        );
    }

    #[test]
    fn rejects_region_max_iter_below_current_iter() {
        // Lowering a live region's max_iter below the lap it is already on would
        // strand the run mid-lap; reject it (ADR-0007 consistency invariant).
        let old = pipeline_with_region(region("review_loop", 5));
        let new = pipeline_with_region(region("review_loop", 2));
        let mut rs = run_state_with_nodes(vec![]);
        rs.laps.insert(
            "review_loop".to_string(),
            LoopLap {
                current_iter: 3,
                done: false,
            },
        );

        let result = validate_run_mutation(&old, &new, &rs);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].node_id, "review_loop");
        assert!(result[0].reason.contains("max_iter=2"));
        assert!(result[0].reason.contains("current iteration is 3"));
    }

    /// CORE-681: a loop of `declared` laps at `lap`, `before` of them played before
    /// the pass a Retry opened; the number of its laps is edited to `edited`.
    fn edit_laps(declared: i64, before: i64, lap: i64, edited: i64) -> Vec<String> {
        let mut rs = run_state_with_nodes(vec![]);
        rs.laps.insert(
            "review_loop".to_string(),
            LoopLap {
                current_iter: lap,
                done: false,
            },
        );
        rs.laps_before_pass
            .insert("review_loop".to_string(), before);
        validate_run_mutation(
            &pipeline_with_region(region("review_loop", declared)),
            &pipeline_with_region(region("review_loop", edited)),
            &rs,
        )
        .into_iter()
        .map(|r| r.reason)
        .collect()
    }

    #[test]
    fn a_region_past_its_declared_number_is_edited_as_long_as_the_number_allows_its_lap() {
        let none: Vec<String> = Vec::new();
        assert_eq!(edit_laps(3, 2, 4, 3), none, "the number is left alone");
        assert_eq!(edit_laps(3, 2, 4, 2), none, "2 + 2: lap 4 is the last one");
        assert_eq!(
            edit_laps(3, 2, 4, 1),
            vec![
                "cannot set max_iter=1 on loop 'review_loop' (its last lap would be 3): \
                 current iteration is 4"
            ]
        );
        assert_eq!(edit_laps(3, 0, 4, 3), none, "raised in flight, left alone");
        assert_eq!(
            edit_laps(5, 0, 4, 3),
            vec!["cannot set max_iter=3 on loop 'review_loop': current iteration is 4"]
        );
    }

    #[test]
    fn the_number_of_laps_of_a_variable_changes_with_the_value_the_run_reads() {
        let laps = |default: i64| {
            let mut r = region("review_loop", 0);
            r.max_iter = Some(serde_yaml::Value::String("$laps".into()));
            let mut p = pipeline_with_region(r);
            p.variables =
                serde_yaml::from_str(&format!("laps: {{ type: int, default: {default} }}"))
                    .unwrap();
            p
        };
        let literal = pipeline_with_region(region("review_loop", 4));
        let launched = |n: i64| HashMap::from([("laps".to_string(), serde_yaml::Value::from(n))]);
        let to = |n: i64| vec![("review_loop".to_string(), n)];
        let (none, six) = (HashMap::new(), launched(6));
        assert_eq!(changed_lap_counts(&laps(3), &laps(3), &none), vec![]);
        assert_eq!(changed_lap_counts(&laps(3), &laps(4), &none), to(4));
        assert_eq!(
            changed_lap_counts(&laps(3), &laps(4), &six),
            vec![],
            "the launch's value wins over the default"
        );
        assert_eq!(changed_lap_counts(&laps(3), &literal, &six), to(4));
        assert_eq!(changed_lap_counts(&literal, &laps(3), &six), to(6));
    }

    #[test]
    fn rejects_removing_member_from_in_flight_region() {
        // Extended taxonomy (#211, ADR-0007 silent case): pulling a member out
        // of a region that is mid-lap would desync the lap barrier — nodes
        // already iterated as part of the lap would no longer be awaited.
        let old = pipeline_with_region(region("review_loop", 5));
        let mut new = pipeline_with_region(region("review_loop", 5));
        new.loops[0].members = vec!["impl".to_string()]; // "rev" pulled out
        let mut rs = run_state_with_nodes(vec![]);
        rs.laps.insert(
            "review_loop".to_string(),
            LoopLap {
                current_iter: 2,
                done: false,
            },
        );

        let result = validate_run_mutation(&old, &new, &rs);
        assert_eq!(result.len(), 1, "got: {result:?}");
        assert_eq!(result[0].node_id, "review_loop");
        assert!(
            result[0].reason.contains("rev") && result[0].reason.contains("in flight"),
            "reason must name the removed member and say the region is in flight; got: {}",
            result[0].reason
        );
    }

    #[test]
    fn allows_removing_member_from_region_not_in_flight() {
        let old = pipeline_with_region(region("review_loop", 5));
        let mut new = pipeline_with_region(region("review_loop", 5));
        new.loops[0].members = vec!["impl".to_string()];
        let rs = run_state_with_nodes(vec![]);

        let result = validate_run_mutation(&old, &new, &rs);
        assert!(result.is_empty(), "got: {result:?}");
    }

    #[test]
    fn allows_adding_member_to_in_flight_region() {
        // Growing a live region is the safe direction — the new member joins
        // the lap barrier from the next lap (same spirit as add node + edge).
        let old = pipeline_with_region(region("review_loop", 5));
        let mut new = pipeline_with_region(region("review_loop", 5));
        new.loops[0].members.push("tester".to_string());
        let mut rs = run_state_with_nodes(vec![]);
        rs.laps.insert(
            "review_loop".to_string(),
            LoopLap {
                current_iter: 2,
                done: false,
            },
        );

        let result = validate_run_mutation(&old, &new, &rs);
        assert!(result.is_empty(), "got: {result:?}");
    }

    #[test]
    fn region_without_active_state_allows_any_max_iter() {
        // No live counter for the region (not yet run / not iterating) ⇒ any
        // max_iter is accepted; the guard only bites a live region.
        let old = pipeline_with_region(region("review_loop", 5));
        let new = pipeline_with_region(region("review_loop", 1));
        let rs = run_state_with_nodes(vec![]);

        let result = validate_run_mutation(&old, &new, &rs);
        assert!(result.is_empty());
    }

    #[test]
    fn rejects_changing_type_of_running_node() {
        // ADR-0007 (amended, #211/#206): a running node is immutable, including
        // its type — spawn used the live pipeline, `pdo complete` replays
        // the run snapshot; a mid-session type swap desyncs the two.
        let old = pipeline(vec![simple_node("a", pipeline::NodeType::Agent)]);
        let new = pipeline(vec![simple_node("a", pipeline::NodeType::Script)]);
        let rs = run_state_with_nodes(vec![("a", NodeProgress::Running)]);

        let result = validate_run_mutation(&old, &new, &rs);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].node_id, "a");
        assert!(
            result[0].reason.contains("type") && result[0].reason.contains("running"),
            "reason must say why the type change is rejected; got: {}",
            result[0].reason
        );
    }

    #[test]
    fn rejects_changing_type_of_awaiting_user_node() {
        // An awaiting_user node still holds its tmux session — same invariant
        // as running.
        let old = pipeline(vec![simple_node("a", pipeline::NodeType::Agent)]);
        let new = pipeline(vec![simple_node("a", pipeline::NodeType::Script)]);
        let rs = run_state_with_nodes(vec![("a", NodeProgress::AwaitingUser)]);

        let result = validate_run_mutation(&old, &new, &rs);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].node_id, "a");
    }

    #[test]
    fn rejects_retyping_running_script_node() {
        // #248 / ADR-0007(d): a live `script` node is immutable including its
        // type — retyping it away (script → agent) mid-run would desync the
        // live pipeline from the run snapshot exactly as for any other node.
        let old = pipeline(vec![simple_node("a", pipeline::NodeType::Script)]);
        let new = pipeline(vec![simple_node("a", pipeline::NodeType::Agent)]);
        let rs = run_state_with_nodes(vec![("a", NodeProgress::Running)]);

        let result = validate_run_mutation(&old, &new, &rs);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].node_id, "a");
        assert!(
            result[0].reason.contains("type") && result[0].reason.contains("running"),
            "reason must explain the retype rejection; got: {}",
            result[0].reason
        );
    }

    #[test]
    fn allows_retyping_pending_script_node() {
        // A not-yet-spawned script node has no session/snapshot to desync — its
        // type is freely editable before it runs.
        let old = pipeline(vec![simple_node("a", pipeline::NodeType::Script)]);
        let new = pipeline(vec![simple_node("a", pipeline::NodeType::Agent)]);
        let rs = run_state_with_nodes(vec![("a", NodeProgress::Pending)]);

        let result = validate_run_mutation(&old, &new, &rs);
        assert!(
            result.is_empty(),
            "retyping a pending script node is allowed; got: {result:?}"
        );
    }

    #[test]
    fn allows_changing_type_of_not_yet_spawned_node() {
        // Extended taxonomy (#211, ADR-0007 silent case): a node not yet
        // spawned (pending, or absent from run state) has no session and no
        // snapshot to desync — its type is freely editable; the scheduler will
        // spawn it from the live pipeline.
        let old = pipeline(vec![
            simple_node("a", pipeline::NodeType::Agent),
            simple_node("b", pipeline::NodeType::Agent),
        ]);
        let new = pipeline(vec![
            simple_node("a", pipeline::NodeType::Script),
            simple_node("b", pipeline::NodeType::Script),
        ]);
        let rs = run_state_with_nodes(vec![("a", NodeProgress::Pending)]);

        let result = validate_run_mutation(&old, &new, &rs);
        assert!(
            result.is_empty(),
            "type change on an unspawned node must be allowed; got: {result:?}"
        );
    }

    #[test]
    fn allows_changing_type_of_completed_node() {
        // A completed node holds no live session; it will not re-run this iter,
        // and a future lap re-spawns from the live pipeline consistently.
        let old = pipeline(vec![simple_node("a", pipeline::NodeType::Agent)]);
        let new = pipeline(vec![simple_node("a", pipeline::NodeType::Script)]);
        let rs = run_state_with_nodes(vec![("a", NodeProgress::Completed)]);

        let result = validate_run_mutation(&old, &new, &rs);
        assert!(result.is_empty());
    }

    #[test]
    fn node_not_in_run_state_treated_as_pending() {
        let old = pipeline(vec![
            simple_node("a", pipeline::NodeType::Agent),
            simple_node("b", pipeline::NodeType::Agent),
        ]);
        let new = pipeline(vec![simple_node("a", pipeline::NodeType::Agent)]);
        let rs = run_state_with_nodes(vec![("a", NodeProgress::Running)]);

        let result = validate_run_mutation(&old, &new, &rs);
        assert!(
            result.is_empty(),
            "node not present in run_state should be treated as pending (deletable)"
        );
    }
}
