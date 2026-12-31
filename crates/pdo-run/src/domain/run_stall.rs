//! Whether a `Running` Run is silently stalled — no live node, nothing the
//! scheduler can spawn — and why. Pure over the scheduler's own outputs.

use crate::domain::scheduler;
use crate::domain::scheduler::dispatcher as scheduler_dispatcher;
use crate::domain::state;

/// Idle window after which a `Running` run with a ready-to-spawn node but no live
/// node is treated as a silent spawn-abort rather than a node about to be driven.
///
/// It bounds **an event-driven spawn** — worktree creation plus a `tmux
/// new-session`, milliseconds of work — so two minutes is three orders of magnitude
/// of headroom. Do NOT "re-align" it on any agent-silence threshold: it is never
/// compared against an agent's silence, and measuring an agent by a duration is
/// exactly what this codebase abandoned.
pub const SPAWN_STALL_GRACE_SECS: i64 = 120;

/// Idle window after which a sandboxed Run stuck at `sandbox_prep = pending` is
/// treated as a lost preparation rather than one still working.
///
/// Deliberately an order of magnitude above [`SPAWN_STALL_GRACE_SECS`]: the two
/// measure different things. This one bounds staging up to a couple of gigabytes of
/// `~/.claude` plus a cold `docker build` — 83-87 s for a 2 GB profile with a warm
/// image, and legitimately minutes on a machine's first build.
pub const SANDBOX_PREP_STALL_GRACE_SECS: i64 = 900;

/// Is something of this Run at work: a node, or an item of a collection, whose
/// node may read another one that already ended (CORE-644)? One that waits for a
/// session slot is: it starts once a slot frees.
pub fn is_at_work(run_state: &state::RunState) -> bool {
    let mut nodes = run_state.nodes.values();
    nodes.any(|n| n.status.can_progress() || !n.waiting_laps().is_empty())
        || !run_state.laps_at_work().is_empty()
}

/// Has a `Running` Run come to rest, so that its end can be read off its
/// routing: nothing at work, nothing to start and no collection to close? With a
/// node that failed, it waits for its user instead of ending ([`has_failure`]).
pub fn nothing_moves(
    run_state: &state::RunState,
    ready: &[scheduler_dispatcher::ReadySpawn],
    loop_seed: &[scheduler::SchedulerAction],
) -> bool {
    run_state.status == state::RunStatus::Running
        && !is_at_work(run_state)
        && run_state.sandbox_spawn_block().is_none()
        && ready.is_empty()
        && loop_seed.is_empty()
        && run_state.collection_states.values().all(|c| c.done)
}

/// Did a node of this Run fail? Its Run does not end by itself: a failure is not
/// buried under an end reached besides.
pub fn has_failure(run_state: &state::RunState) -> bool {
    run_state.nodes.values().any(is_failed)
}

/// Did `node` fail, and wait for a person to start it again?
pub fn is_failed(node: &state::NodeState) -> bool {
    use state::NodeStatus::{Failed, Stale};
    matches!(node.status, Failed | Stale)
}

/// Is the last event old enough for what it started to have shown up? An
/// unknown age is not.
pub fn is_past_spawn_grace(idle_secs: Option<i64>) -> bool {
    idle_secs.is_some_and(|s| s >= SPAWN_STALL_GRACE_SECS)
}

/// Why a `Running` Run is stuck: no node that can drive it forward, and nothing
/// the scheduler can start. `cause` says it when no node is to blame
/// ([`crate::domain::stall_cause::stall_cause`]).
///
/// `None` when the Run still has a path forward, or is legitimately awaiting a
/// human. A Run past `End` is the caller's to end first: here it reads as stuck.
/// `idle_secs` distinguishes a node *about to be driven* (idle ≈ 0) from one
/// silently wedged.
///
/// Pure over the already-computed scheduler outputs, so the schedulability oracle
/// IS the real scheduler and this can never drift from it.
pub fn run_stall_reason(
    run_state: &state::RunState,
    ready: &[scheduler_dispatcher::ReadySpawn],
    loop_seed: &[scheduler::SchedulerAction],
    idle_secs: Option<i64>,
    cause: impl FnOnce() -> String,
) -> Option<String> {
    // Only a Running run can silently stall. AwaitingUser is a legitimate live
    // state; Paused/Halted/terminal need no reconciliation.
    if run_state.status != state::RunStatus::Running || is_at_work(run_state) {
        return None;
    }

    // A sandboxed Run between `SandboxPrepStarted` and `SandboxPrepReady` looks
    // EXACTLY like a silent spawn-abort — ready node, no live node, and an idle clock
    // ticking up because the prep emits no event while it works. It is not one:
    // `spawn_node` is deliberately deferring and `SandboxPrepReady` will replay it,
    // and a cold `docker build` overruns the 120 s window comfortably.
    //
    // A LONGER grace, NOT an exemption: deferring for ever would trade a false failure
    // for a silent stall. Must come before the `ready` / `loop_seed` arms, because it
    // explains the whole class — while the prep is pending NOTHING in this Run can
    // start, whatever the scheduler proposes.
    if let Some(block) = run_state.sandbox_spawn_block() {
        if idle_secs.is_some_and(|s| s >= SANDBOX_PREP_STALL_GRACE_SECS) {
            return Some(format!(
                "run_stalled: {block}; idle {}s past the {SANDBOX_PREP_STALL_GRACE_SECS}s \
                 sandbox-prep grace — the preparation task is gone and nothing will \
                 re-drive this run (#445)",
                idle_secs.unwrap_or_default()
            ));
        }
        return None;
    }

    // A node the scheduler can spawn but no live node to run it.
    // `compute_ready_to_spawn` only returns nodes with NO state (or a Completed
    // loop-back), so a node an `advance_run` reached would already be `Running` or
    // `Waiting` — never still "ready". Its presence means `advance_run` never
    // completed for it. Past the grace window the spawn silently aborted (a panic
    // `spawn_node`'s catch missed, or a dropped completion future); below it, defer,
    // because `advance_run` is about to drive it.
    let past_grace = is_past_spawn_grace(idle_secs);
    if !ready.is_empty() {
        if past_grace {
            let mut names: Vec<&str> = ready.iter().map(|r| r.node_id.as_str()).collect();
            names.sort_unstable();
            names.dedup();
            return Some(format!(
                "run_stalled: ready node(s) never driven — no live node, idle {}s \
                 (silent spawn-abort, #279): {}",
                idle_secs.unwrap_or_default(),
                names.join(", ")
            ));
        }
        return None;
    }

    // The same for a loop the scheduler would seed.
    if !loop_seed.is_empty() {
        let loops: Vec<&str> = loop_seed
            .iter()
            .filter_map(|action| match action {
                scheduler::SchedulerAction::LoopIterStarted { loop_node_id, .. } => {
                    Some(loop_node_id.as_str())
                }
                _ => None,
            })
            .collect();
        return past_grace.then(|| {
            format!(
                "run_stalled: nothing is running and loop(s) never started: {}",
                loops.join(", ")
            )
        });
    }

    // Laps of an open collection region that were never started: the barrier can
    // never fire, so `should_complete_run` can never complete the run, and nothing
    // will ever mark a node `Stale` (the liveness sweep only inspects live tmux
    // sessions, and there are none).
    //
    // Same idle grace as the arms above, so a fan-out burst caught mid-flight is
    // never mistaken for a wedge.
    let missing_laps: Vec<String> = run_state
        .collection_states
        .values()
        .filter(|cs| !cs.done)
        .flat_map(|cs| {
            let node = run_state.nodes.get(cs.entry.as_str());
            (1..=cs.total_items)
                .filter(move |lap| {
                    !node.is_some_and(|n| n.iterations.iter().any(|it| it.iter == *lap))
                })
                .map(|lap| format!("{}#{lap}/{}", cs.region_id, cs.total_items))
        })
        .collect();
    if !missing_laps.is_empty() {
        if past_grace {
            return Some(format!(
                "run_stalled: collection region lap(s) never started — no live node, \
                 idle {}s; the barrier can never fire (#453): {}",
                idle_secs.unwrap_or_default(),
                missing_laps.join(", ")
            ));
        }
        return None;
    }

    // Every item ran, and one of them ended without a result: the barrier waits for
    // it, and only a person starts it again. A Retry of another item had lifted the
    // wait its failure had put the Run in (CORE-644).
    //
    // A `Stopped` item gets the same idle grace as above: a Retry stops the item at
    // work before it resets it, and must not be parked in between.
    let blocked = blocked_items(run_state);
    if !blocked.is_empty() {
        if blocked.iter().any(|item| item.stopped) && !past_grace {
            return None;
        }
        let names: Vec<String> = blocked
            .iter()
            .map(|item| format!("{} item {}", item.node_id, item.lap))
            .collect();
        return Some(blocked_behind(&names.join(", ")));
    }

    // A node in a terminal but non-Completed state, whose downstream can never be
    // scheduled: said at once, but for an open region, which a command or its
    // routing may be about to drive on.
    let mut blockers: Vec<&str> = run_state
        .nodes
        .values()
        .filter(|n| is_failed(n) || n.status == state::NodeStatus::Stopped)
        .map(|n| n.node_id.as_str())
        .collect();
    if !blockers.is_empty() && (past_grace || !run_state.has_open_region()) {
        blockers.sort_unstable();
        return Some(blocked_behind(&blockers.join(", ")));
    }

    // Nothing to blame, yet nothing moves: a completion's tail may still be
    // routing, so only past the grace.
    past_grace.then(|| nothing_can_start(&cause()))
}

/// Why a Run at rest waits for its user, no node to blame.
pub fn nothing_can_start(cause: &str) -> String {
    format!("run_stalled: nothing is running and nothing can start: {cause}")
}

/// Why a Run waits for its user, the nodes to blame named.
pub fn blocked_behind(blockers: &str) -> String {
    format!("run_stalled: no live node and nothing schedulable; blocked behind: {blockers}")
}

/// An item of an open collection that ended without a result.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct BlockedItem<'a> {
    node_id: &'a str,
    lap: i64,
    stopped: bool,
}

/// The items that keep the barrier of an open collection from firing, by node
/// then item. An `Interrupted` one is not among them: the projection already
/// makes its Run wait.
fn blocked_items(run_state: &state::RunState) -> Vec<BlockedItem<'_>> {
    use state::NodeStatus::{Failed, Stale, Stopped};
    let governed = |id: &str| {
        let mut collections = run_state.collection_states.values();
        collections.any(|c| !c.done && c.governs(id))
    };
    let mut items: Vec<BlockedItem> = run_state
        .nodes
        .values()
        .filter(|n| governed(&n.node_id))
        .flat_map(|n| n.iterations.iter().map(move |lap| (n, lap)))
        .filter(|(_, lap)| matches!(lap.status, Failed | Stale | Stopped))
        .map(|(n, lap)| BlockedItem {
            node_id: &n.node_id,
            lap: lap.iter,
            stopped: lap.status == Stopped,
        })
        .collect();
    items.sort_unstable();
    items
}

#[cfg(test)]
mod tests {
    #![allow(unused_imports)]
    use super::*;
    use crate::domain::scheduler;
    use crate::domain::scheduler::dispatcher as scheduler_dispatcher;
    use pdo_pipeline::domain::pipeline;
    use pretty_assertions::assert_eq;
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};

    /// A Run's events, its state and their projection, as these tests read them.
    mod event_log {
        pub use crate::domain::event::*;
        pub use crate::domain::projection::*;
        pub use crate::domain::state::*;
    }

    fn doc_node_def(id: &str) -> pipeline::NodeDef {
        pipeline::NodeDef {
            free_live_artifacts: false,
            live_artifacts: Vec::new(),
            skills: Vec::new(),
            isolated_worktree: None,
            id: id.into(),
            name: id.into(),
            node_type: pipeline::NodeType::Agent,
            inputs: Vec::new(),
            outputs: Vec::new(),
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

    fn edge(src: &str, tgt: &str) -> pipeline::EdgeDef {
        pipeline::EdgeDef {
            source: pipeline::EdgeSource::single(src, "out"),
            target: pipeline::EdgeEndpoint {
                node: tgt.into(),
                port: "in".into(),
            },
            reason: None,
            when: None,
            is_else: false,
            repeated: false,
            ..Default::default()
        }
    }

    /// Two non-isolated nodes wired `a -> b`. `a` is the entry node (no incoming
    /// edges), `b` only spawns once `a` completes.
    fn linear_two_node_pipeline() -> pipeline::PipelineDef {
        pipeline::PipelineDef {
            name: "linear".into(),
            version: None,
            variables: HashMap::new(),
            nodes: vec![doc_node_def("a"), doc_node_def("b")],
            edges: vec![edge("a", "b")],
            loops: Vec::new(),
            notes: Vec::new(),
            prompt_required: false,
            grid_size: None,
            wait_for_started_nodes: false,
        }
    }

    /// The #453 projection: a `collection` region open at `total_items`, whose
    /// entry ran `started_laps` of them and completed every one it ran. Every
    /// node projects Completed, no session is alive, nothing is `Stale` — the
    /// exact shape `run_stall_reason` used to walk through without biting.
    fn run_state_collection_wedged(
        run_id: &str,
        total_items: i64,
        started_laps: i64,
    ) -> event_log::RunState {
        let mut rs = event_log::RunState::new(run_id.into(), "linear".into());
        rs.status = event_log::RunStatus::Running;
        rs.collection_states.insert(
            "topics_fanout".into(),
            event_log::CollectionState {
                region_id: "topics_fanout".into(),
                total_items,
                done: false,
                entry: "b".into(),
                members: vec!["b".into()],
            },
        );
        for (node_id, iters) in [("a", 1), ("b", started_laps)] {
            rs.nodes.insert(
                node_id.into(),
                event_log::NodeState {
                    missing_skills: Vec::new(),
                    skipped_skills: Vec::new(),
                    declared_env: Vec::new(),
                    agent: None,
                    skills: None,
                    isolated_worktree: None,
                    harness: None,
                    cost: None,
                    node_id: node_id.into(),
                    status: event_log::NodeStatus::Completed,
                    iter: iters,
                    started_at: None,
                    completed_at: None,
                    failure_reason: None,
                    skip_reason: None,
                    pruned: false,
                    iterations: (1..=iters)
                        .map(|iter| event_log::IterationInfo {
                            iter,
                            status: event_log::NodeStatus::Completed,
                            started_at: None,
                            completed_at: None,
                            interactive: false,
                            completion_released: false,
                            waited_ms: 0,
                            open_wait_since: None,
                        })
                        .collect(),
                    frontmatter_retries: 0,
                    frontmatter_violations: Vec::new(),
                    missing_outputs: Vec::new(),
                    delivery: None,
                    awaiting: None,
                    set_aside: false,
                },
            );
        }
        rs
    }

    fn run_state_failed_node(node_id: &str) -> event_log::RunState {
        run_state_with_node(
            "20260613-012555-stall",
            node_id,
            "agent",
            event_log::NodeStatus::Failed,
            1,
        )
    }

    /// A sandboxed Run mid-prep with a `full` staging profile — the projection the
    /// reconciler sees while the spawn is legitimately deferred.
    fn run_state_sandbox_mid_prep(run_id: &str) -> event_log::RunState {
        let mut rs = event_log::RunState::new(run_id.into(), "linear".into());
        rs.sandbox = event_log::SandboxMode::Profile("full".into());
        rs.sandbox_prep = Some(event_log::SandboxPrepState::Pending);
        rs
    }

    fn run_state_with_node(
        run_id: &str,
        node_id: &str,
        node_type: &str,
        status: event_log::NodeStatus,
        iter: i64,
    ) -> event_log::RunState {
        let mut rs = event_log::RunState::new(run_id.into(), "test".into());
        rs.node_defs.push(event_log::NodeDefInfo {
            isolated_worktree: None,
            orchestrator: false,
            on_demand: false,
            id: node_id.into(),
            name: None,
            node_type: node_type.into(),
            view_x: None,
            view_y: None,
            inputs: Vec::new(),
            outputs: Vec::new(),
        });
        rs.nodes.insert(
            node_id.into(),
            event_log::NodeState {
                missing_skills: Vec::new(),
                skipped_skills: Vec::new(),
                declared_env: Vec::new(),
                agent: None,
                skills: None,
                isolated_worktree: None,
                harness: None,
                cost: None,
                node_id: node_id.into(),
                status,
                iter,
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
            },
        );
        rs
    }

    /// [`run_stall_reason`], the cause it asks for left as `<cause>`.
    fn stalled(
        run_state: &event_log::RunState,
        ready: &[scheduler_dispatcher::ReadySpawn],
        loop_seed: &[scheduler::SchedulerAction],
        idle_secs: Option<i64>,
    ) -> Option<String> {
        run_stall_reason(run_state, ready, loop_seed, idle_secs, || "<cause>".into())
    }

    const NOTHING_STARTS: &str = "run_stalled: nothing is running and nothing can start: <cause>";

    #[test]
    fn run_stall_reason_flags_a_running_run_with_a_failed_entry_and_nothing_schedulable() {
        // #214 added scope: a Running run whose only progress hinge (entry node
        // `a`) is Failed has no live node and nothing the scheduler can spawn —
        // `b` depends on `a` completing, which will never happen. The run would
        // otherwise sit Running forever (silent stall). Reconcile it terminal
        // with a cause that explains why nothing can advance.
        let pipeline = linear_two_node_pipeline();
        let run_state = run_state_failed_node("a");

        let ready = scheduler_dispatcher::compute_ready_to_spawn(&pipeline, &run_state);
        let loop_seed =
            scheduler::seed_pending_loops(&pipeline, &run_state, &HashMap::new(), &HashMap::new());
        assert!(ready.is_empty(), "precondition: nothing schedulable");
        assert!(loop_seed.is_empty(), "precondition: no loop to seed");

        let reason = stalled(&run_state, &ready, &loop_seed, None)
            .expect("a Running run with no live node and nothing schedulable is stuck");
        assert!(
            reason.contains("a"),
            "stall cause {reason:?} must name the failed node blocking progress"
        );
    }

    #[test]
    fn run_stall_reason_never_flags_a_fresh_run_with_a_schedulable_entry() {
        // A Running run where no node has started yet is the normal initial
        // state: the entry node is schedulable. Reconciling it would kill every
        // run the instant it is created. Must return None.
        let pipeline = linear_two_node_pipeline();
        let run_state = event_log::RunState::new("20260613-fresh".into(), "linear".into());

        let ready = scheduler_dispatcher::compute_ready_to_spawn(&pipeline, &run_state);
        let loop_seed =
            scheduler::seed_pending_loops(&pipeline, &run_state, &HashMap::new(), &HashMap::new());
        assert!(!ready.is_empty(), "precondition: entry node is schedulable");

        assert!(
            stalled(&run_state, &ready, &loop_seed, None).is_none(),
            "a run with a schedulable node has a path forward — never reconcile it"
        );
    }

    #[test]
    fn run_stall_reason_never_flags_a_run_with_a_live_node() {
        // A node actively Running keeps the run alive even if the scheduler has
        // nothing else queued. Reconciling here would race the live work to a
        // false RunFailed. Must return None regardless of empty scheduler output.
        let pipeline = linear_two_node_pipeline();
        let run_state = run_state_with_node(
            "20260613-live",
            "a",
            "agent",
            event_log::NodeStatus::Running,
            1,
        );

        let ready = scheduler_dispatcher::compute_ready_to_spawn(&pipeline, &run_state);
        let loop_seed =
            scheduler::seed_pending_loops(&pipeline, &run_state, &HashMap::new(), &HashMap::new());

        assert!(
            stalled(&run_state, &ready, &loop_seed, None).is_none(),
            "a live Running node means the run can still finish — never reconcile it"
        );
    }

    #[test]
    fn run_stall_reason_never_flags_a_run_awaiting_a_human() {
        // AwaitingUser is a legitimate live state (interactive node waiting on a
        // person). It is not a silent stall and must never be auto-failed.
        let pipeline = linear_two_node_pipeline();
        let mut run_state = run_state_with_node(
            "20260613-await",
            "a",
            "agent",
            event_log::NodeStatus::AwaitingUser,
            1,
        );
        run_state.status = event_log::RunStatus::AwaitingUser;

        let ready = scheduler_dispatcher::compute_ready_to_spawn(&pipeline, &run_state);
        let loop_seed =
            scheduler::seed_pending_loops(&pipeline, &run_state, &HashMap::new(), &HashMap::new());

        assert!(
            stalled(&run_state, &ready, &loop_seed, None).is_none(),
            "an AwaitingUser run is waiting on a human, not stalled"
        );
    }

    /// A Run at lap 2 of a loop, `a` settled as `status`, nothing else started.
    fn run_state_in_a_loop(status: event_log::NodeStatus) -> event_log::RunState {
        let mut run_state = run_state_with_node("20261224-loop", "a", "agent", status, 2);
        run_state.loop_states.insert(
            "review_loop".into(),
            event_log::LoopState {
                loop_node_id: "review_loop".into(),
                current_iter: 2,
                max_iter: 3,
                break_received: false,
                done: false,
            },
        );
        run_state
    }

    /// CORE-645: an open loop is no reason to wait for ever. Its routing may
    /// still be about to write its next lap, hence the grace.
    #[test]
    fn a_run_whose_loop_nothing_drives_on_is_flagged_past_the_grace() {
        let run_state = run_state_in_a_loop(event_log::NodeStatus::Completed);
        let at = |idle| stalled(&run_state, &[], &[], idle);
        assert_eq!(at(None), None);
        assert_eq!(at(Some(SPAWN_STALL_GRACE_SECS - 1)), None);
        let reason = at(Some(SPAWN_STALL_GRACE_SECS));
        assert_eq!(reason.as_deref(), Some(NOTHING_STARTS));
    }

    #[test]
    fn a_failed_node_in_an_open_loop_is_named_past_the_grace() {
        let run_state = run_state_in_a_loop(event_log::NodeStatus::Stopped);
        let at = |idle| stalled(&run_state, &[], &[], Some(idle));
        assert_eq!(at(SPAWN_STALL_GRACE_SECS - 1), None);
        let reason = at(SPAWN_STALL_GRACE_SECS).unwrap();
        assert!(reason.ends_with("blocked behind: a"), "{reason}");
    }

    #[test]
    fn a_run_with_no_node_to_blame_is_flagged_past_the_grace() {
        let run_state = run_state_with_node(
            "20261224-forced",
            "a",
            "agent",
            event_log::NodeStatus::Completed,
            1,
        );
        let at = |idle| stalled(&run_state, &[], &[], idle);
        assert_eq!(at(None), None);
        assert_eq!(at(Some(SPAWN_STALL_GRACE_SECS - 1)), None);
        let reason = at(Some(SPAWN_STALL_GRACE_SECS));
        assert_eq!(reason.as_deref(), Some(NOTHING_STARTS));
    }

    #[test]
    fn a_loop_never_seeded_is_flagged_past_the_grace() {
        let run_state = event_log::RunState::new("20261224-seed".into(), "loop".into());
        let seed = [
            scheduler::SchedulerAction::LoopIterStarted {
                loop_node_id: "lp".into(),
                iter: 1,
                max_iter: 3,
            },
            scheduler::SchedulerAction::Spawn {
                node_id: "body".into(),
                iter: 1,
            },
        ];
        let at = |idle| stalled(&run_state, &[], &seed, Some(idle));
        assert_eq!(at(SPAWN_STALL_GRACE_SECS - 1), None);
        assert_eq!(
            at(SPAWN_STALL_GRACE_SECS).as_deref(),
            Some("run_stalled: nothing is running and loop(s) never started: lp")
        );
    }

    #[test]
    fn a_run_moves_while_something_is_at_work_or_can_start() {
        use event_log::NodeStatus::*;
        let of = |status| run_state_with_node("20261224-moves", "a", "agent", status, 1);
        for still in [Completed, Skipped, Stopped, Failed, Stale] {
            assert!(nothing_moves(&of(still.clone()), &[], &[]), "{still:?}");
            let failed = matches!(still, Failed | Stale);
            assert_eq!(has_failure(&of(still)), failed);
        }
        for moving in [Running, Waiting, AwaitingUser] {
            assert!(!nothing_moves(&of(moving.clone()), &[], &[]), "{moving:?}");
        }
        let ready = scheduler_dispatcher::ReadySpawn {
            node_id: "b".into(),
            iter: 1,
        };
        assert!(!nothing_moves(&of(Completed), &[ready], &[]));
        let mut paused = of(Completed);
        paused.status = event_log::RunStatus::Paused;
        assert!(!nothing_moves(&paused, &[], &[]));
        let preparing = run_state_sandbox_mid_prep("20261224-prep");
        assert!(!nothing_moves(&preparing, &[], &[]));
        let collection = run_state_collection_wedged("20261224-items", 2, 2);
        assert!(!nothing_moves(&collection, &[], &[]));
    }

    #[test]
    fn run_stall_reason_never_flags_a_run_with_a_waiting_node_behind_a_blocker() {
        // A run with a throttled `Waiting` node behind a `Stale`/`Failed` blocker is
        // NOT stalled: the `Waiting` node spawns the instant a slot frees, and
        // `can_progress()` INCLUDES `Waiting` precisely so this run is left alone.
        //
        // Collapsing onto the admission `holds_session()` set, which EXCLUDES
        // `Waiting`, would see "no live node", find the `Stale` blocker, and reconcile
        // a healthy throttled run to Failed.
        let pipeline = linear_two_node_pipeline();
        let mut run_state =
            event_log::RunState::new("20260629-waiting-blocker".into(), "linear".into());
        // Entry node `a` is Stale (a concrete blocker for the fail-fast path).
        run_state.nodes.insert(
            "a".into(),
            event_log::NodeState {
                missing_skills: Vec::new(),
                skipped_skills: Vec::new(),
                declared_env: Vec::new(),
                agent: None,
                skills: None,
                isolated_worktree: None,
                harness: None,
                cost: None,
                node_id: "a".into(),
                status: event_log::NodeStatus::Stale,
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
            },
        );
        // Node `b` is throttled `Waiting`: ready but no admission slot yet. No
        // node is Running/AwaitingUser, so only `can_progress`'s inclusion of
        // `Waiting` keeps this run from being declared stalled.
        run_state.nodes.insert(
            "b".into(),
            event_log::NodeState {
                missing_skills: Vec::new(),
                skipped_skills: Vec::new(),
                declared_env: Vec::new(),
                agent: None,
                skills: None,
                isolated_worktree: None,
                harness: None,
                cost: None,
                node_id: "b".into(),
                status: event_log::NodeStatus::Waiting,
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
            },
        );

        let ready = scheduler_dispatcher::compute_ready_to_spawn(&pipeline, &run_state);
        let loop_seed =
            scheduler::seed_pending_loops(&pipeline, &run_state, &HashMap::new(), &HashMap::new());
        assert!(
            ready.is_empty(),
            "precondition: nothing schedulable (the Stale node never completes, \
             so `b`'s input edge is unsatisfied)"
        );
        assert!(loop_seed.is_empty(), "precondition: no loop to seed");

        assert!(
            stalled(&run_state, &ready, &loop_seed, None).is_none(),
            "a Waiting node can still progress (it spawns when a slot frees) — \
             a run behind a blocker but holding a Waiting node is NOT stalled"
        );
    }

    #[test]
    fn run_stall_reason_flags_a_ready_node_never_driven_past_grace() {
        // #279 Layer 2. After a silent spawn-abort the next node has NO event at
        // all, so the scheduler still computes it as `ready` — the pre-#279 guard
        // returned None ("about to be driven"). But with no live node and the run
        // gone idle past the grace window, `advance_run` never completed for it
        // and nothing will re-drive it (advance_run is event-triggered, the stale
        // detector only inspects live sessions). Fail loud rather than wedge.
        let pipeline = linear_two_node_pipeline();
        let run_state = event_log::RunState::new("20260630-spawn-abort".into(), "linear".into());

        let ready = scheduler_dispatcher::compute_ready_to_spawn(&pipeline, &run_state);
        let loop_seed =
            scheduler::seed_pending_loops(&pipeline, &run_state, &HashMap::new(), &HashMap::new());
        assert!(
            !ready.is_empty(),
            "precondition: entry node `a` is ready with no event (the orphan signature)"
        );
        assert!(
            run_state.nodes.values().all(|n| !n.status.can_progress()),
            "precondition: no live node"
        );

        let reason = stalled(&run_state, &ready, &loop_seed, Some(SPAWN_STALL_GRACE_SECS)).expect(
            "a ready node idle past the grace window with no live node is a #279 silent abort",
        );
        assert!(
            reason.contains("#279): a"),
            "cause {reason:?} must name the undriven node and reference #279"
        );
    }

    #[test]
    fn run_stall_reason_defers_a_ready_node_within_the_grace_window() {
        // The normal initial state of every run: the entry node is ready and
        // `advance_run` is about to drive it. Failing here would kill a healthy
        // run mid-spawn. Within the grace window the idle dimension defers.
        let pipeline = linear_two_node_pipeline();
        let run_state = event_log::RunState::new("20260630-mid-spawn".into(), "linear".into());

        let ready = scheduler_dispatcher::compute_ready_to_spawn(&pipeline, &run_state);
        let loop_seed =
            scheduler::seed_pending_loops(&pipeline, &run_state, &HashMap::new(), &HashMap::new());
        assert!(!ready.is_empty(), "precondition: entry node is ready");

        assert!(
            stalled(
                &run_state,
                &ready,
                &loop_seed,
                Some(SPAWN_STALL_GRACE_SECS - 1),
            )
            .is_none(),
            "a ready node within the grace window is about to be driven — never fail it"
        );
    }

    #[test]
    fn run_stall_reason_defers_a_sandboxed_run_still_preparing_past_the_spawn_grace() {
        // #445, the false-positive half. A sandboxed Run between SandboxPrepStarted
        // and SandboxPrepReady has an entry node the scheduler reports ready, no live
        // node, and — because the prep emits nothing while it works — an idle clock
        // that keeps ticking. That is the #279 orphan signature exactly, so without a
        // sandbox arm the reconciler would fail every prep slower than 120 s: measured
        // 83-87 s for a 2 GB profile, and minutes on a cold `docker build`. Failing
        // those Runs would defeat the precondition that just saved them.
        let pipeline = linear_two_node_pipeline();
        let run_state = run_state_sandbox_mid_prep("20260725-sbx-preparing");

        let ready = scheduler_dispatcher::compute_ready_to_spawn(&pipeline, &run_state);
        let loop_seed =
            scheduler::seed_pending_loops(&pipeline, &run_state, &HashMap::new(), &HashMap::new());
        assert!(
            !ready.is_empty(),
            "precondition: the deferred entry node is still in the ready set"
        );

        assert!(
            stalled(
                &run_state,
                &ready,
                &loop_seed,
                Some(SPAWN_STALL_GRACE_SECS * 2),
            )
            .is_none(),
            "a Run whose container is still being built is preparing, not stalled — \
             it must survive well past the 120s spawn-stall window"
        );
    }

    #[test]
    fn run_stall_reason_flags_a_sandbox_prep_lost_past_its_own_grace() {
        // The other half: deferring for ever would trade a false failure for a silent
        // stall, which ADR-0004 forbids just as strongly. Past the sandbox-prep grace
        // the preparation task is genuinely gone (killed with a previous daemon,
        // panicked outside its catch) and nothing will ever emit SandboxPrepReady, so
        // the Run is failed with a cause that names the sandbox instead of blaming
        // tmux — the diagnosability complaint in the report.
        let pipeline = linear_two_node_pipeline();
        let run_state = run_state_sandbox_mid_prep("20260725-sbx-lost");

        let ready = scheduler_dispatcher::compute_ready_to_spawn(&pipeline, &run_state);
        let loop_seed =
            scheduler::seed_pending_loops(&pipeline, &run_state, &HashMap::new(), &HashMap::new());

        let reason = stalled(
            &run_state,
            &ready,
            &loop_seed,
            Some(SANDBOX_PREP_STALL_GRACE_SECS),
        )
        .expect("a prep pending past its grace window is a lost preparation, not work in flight");
        assert!(
            reason.contains("sandbox prep") && reason.contains("#445"),
            "cause {reason:?} must name the sandbox preparation rather than tmux"
        );
    }

    #[test]
    fn run_stall_reason_defers_a_ready_node_when_idle_is_unknown() {
        // Unknown idle (no parseable event timestamp) must never trigger the
        // fail-fast: only a *measured* idle past the grace window does. Fail-open
        // here would regress the pre-#279 "ready set ⇒ defer" guarantee.
        let pipeline = linear_two_node_pipeline();
        let run_state = event_log::RunState::new("20260630-unknown-idle".into(), "linear".into());

        let ready = scheduler_dispatcher::compute_ready_to_spawn(&pipeline, &run_state);
        let loop_seed =
            scheduler::seed_pending_loops(&pipeline, &run_state, &HashMap::new(), &HashMap::new());

        assert!(
            stalled(&run_state, &ready, &loop_seed, None).is_none(),
            "unknown idle must never fail a run — the ready node may be about to spawn"
        );
    }

    #[test]
    fn run_stall_reason_never_flags_a_live_node_even_past_grace() {
        // The live-node guard precedes the idle check: a Running node idle past
        // the grace window is healthy long-running work (a slow agent), never a
        // #279 stall. (`idle` measures the event log, not the node's own work.)
        let pipeline = linear_two_node_pipeline();
        let run_state = run_state_with_node(
            "20260630-live-old",
            "a",
            "agent",
            event_log::NodeStatus::Running,
            1,
        );

        let ready = scheduler_dispatcher::compute_ready_to_spawn(&pipeline, &run_state);
        let loop_seed =
            scheduler::seed_pending_loops(&pipeline, &run_state, &HashMap::new(), &HashMap::new());

        assert!(
            stalled(&run_state, &ready, &loop_seed, Some(100_000)).is_none(),
            "a live Running node is never a stall, regardless of how long the log has been idle"
        );
    }

    #[test]
    fn run_stall_reason_flags_a_collection_region_whose_laps_never_started() {
        // #453, the silent half. The engine fix means this state should no longer
        // occur, but nothing else in the daemon can see it if it does: `is_stalled`
        // needs a `Stale` node and only live tmux sessions ever become `Stale`, and
        // there are none. So the run reported `"stalled": false` for ever while the
        // barrier could never fire. Characterised now, and failed loud.
        let pipeline = linear_two_node_pipeline();
        let run_state = run_state_collection_wedged("20260727-wedged", 2, 1);

        let ready = scheduler_dispatcher::compute_ready_to_spawn(&pipeline, &run_state);
        let loop_seed =
            scheduler::seed_pending_loops(&pipeline, &run_state, &HashMap::new(), &HashMap::new());
        assert!(
            run_state.nodes.values().all(|n| !n.status.can_progress()),
            "precondition: no live node — the wedge signature"
        );

        let reason = stalled(&run_state, &ready, &loop_seed, Some(SPAWN_STALL_GRACE_SECS))
            .expect("an open collection region missing a lap, with no live node, is a stall");
        assert!(
            reason.contains("#453") && reason.contains("topics_fanout#2/2"),
            "cause {reason:?} must name the region and the missing lap"
        );
    }

    #[test]
    fn run_stall_reason_defers_a_collection_fan_out_within_the_grace_window() {
        // The healthy transient: `CollectionStarted` is appended and the laps are
        // spawning right now. Below the grace window nothing is failed.
        let pipeline = linear_two_node_pipeline();
        let run_state = run_state_collection_wedged("20260727-fanning-out", 2, 1);

        let ready = scheduler_dispatcher::compute_ready_to_spawn(&pipeline, &run_state);
        let loop_seed =
            scheduler::seed_pending_loops(&pipeline, &run_state, &HashMap::new(), &HashMap::new());

        assert!(
            stalled(
                &run_state,
                &ready,
                &loop_seed,
                Some(SPAWN_STALL_GRACE_SECS - 1),
            )
            .is_none(),
            "a fan-out caught mid-burst is not a wedge"
        );
    }

    /// Every item ended, and the barrier did not fire: the daemon stopped in
    /// between, and nothing fires it later.
    #[test]
    fn a_collection_whose_items_all_ran_is_flagged_past_the_grace() {
        let run_state = run_state_collection_wedged("20260727-all-laps", 2, 2);
        let at = |idle| stalled(&run_state, &[], &[], Some(idle));
        assert_eq!(at(SPAWN_STALL_GRACE_SECS - 1), None);
        let reason = at(SPAWN_STALL_GRACE_SECS);
        assert_eq!(reason.as_deref(), Some(NOTHING_STARTS));
    }

    /// The stall of a Run whose collection `b` has one lap per status of `laps`,
    /// read `idle` seconds after its last event. The node reads `node`.
    fn stall_of_items(
        node: event_log::NodeStatus,
        laps: &[event_log::NodeStatus],
        idle: i64,
    ) -> Option<String> {
        let pipeline = linear_two_node_pipeline();
        let items = laps.len() as i64;
        let mut run_state = run_state_collection_wedged("20261226-items", items, items);
        let b = run_state.nodes.get_mut("b").unwrap();
        b.status = node;
        for (row, status) in b.iterations.iter_mut().zip(laps) {
            row.status = status.clone();
        }
        let ready = scheduler_dispatcher::compute_ready_to_spawn(&pipeline, &run_state);
        let loop_seed =
            scheduler::seed_pending_loops(&pipeline, &run_state, &HashMap::new(), &HashMap::new());
        stalled(&run_state, &ready, &loop_seed, Some(idle))
    }

    #[test]
    fn a_failed_item_stalls_its_collection_once_the_others_have_ended() {
        use event_log::NodeStatus::{Completed, Failed, Running};
        let blocked = |items: &str| {
            let why = "run_stalled: no live node and nothing schedulable; blocked behind: ";
            Some(format!("{why}{items}"))
        };
        // The node reads its last ended item: completed, or failed.
        for node in [Completed, Failed] {
            let laps = [Completed, Failed, Completed];
            assert_eq!(stall_of_items(node, &laps, 0), blocked("b item 2"));
        }
        let laps = [Failed, Completed, Failed];
        assert_eq!(
            stall_of_items(Completed, &laps, 0),
            blocked("b item 1, b item 3")
        );
        // An item still at work, whatever its node reads.
        for node in [Completed, Failed] {
            assert_eq!(stall_of_items(node, &[Running, Failed], 100_000), None);
        }
    }

    /// A Retry stops the item at work before it resets it: read in between, the
    /// Run is not stalled.
    #[test]
    fn a_stopped_item_stalls_its_collection_past_the_grace_window() {
        use event_log::NodeStatus::{Completed, Failed, Stopped};
        for laps in [[Completed, Stopped], [Failed, Stopped]] {
            let at = |idle| stall_of_items(Stopped, &laps, idle);
            assert_eq!(at(SPAWN_STALL_GRACE_SECS - 1), None);
            let reason = at(SPAWN_STALL_GRACE_SECS).expect("nothing moves any more");
            assert!(reason.ends_with("b item 2"), "{reason}");
        }
    }
}
