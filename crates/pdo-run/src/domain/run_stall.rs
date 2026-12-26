//! Whether a `Running` Run is silently stalled — no live node, nothing the
//! scheduler can spawn — and why. Pure over the scheduler's own outputs.

use crate::domain::scheduler;
use crate::domain::scheduler::dispatcher as scheduler_dispatcher;
use crate::domain::state;
use pdo_pipeline::domain::pipeline;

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

/// Decide whether a `Running` run is **stuck in a terminal-but-unreconciled
/// state**: no node that can drive it forward, no new work the scheduler can
/// produce, yet not `all completed` (that case is `maybe_complete_run`'s job).
///
/// `None` when the run still has a path forward, or is legitimately awaiting a
/// human. `idle_secs` distinguishes a node *about to be driven* (idle ≈ 0) from one
/// silently wedged.
///
/// Pure over the already-computed scheduler outputs, so the schedulability oracle
/// IS the real scheduler and this can never drift from it.
pub fn run_stall_reason(
    pipeline: &pipeline::PipelineDef,
    run_state: &state::RunState,
    ready: &[scheduler_dispatcher::ReadySpawn],
    loop_seed: &[scheduler::SchedulerAction],
    idle_secs: Option<i64>,
) -> Option<String> {
    // Only a Running run can silently stall. AwaitingUser is a legitimate live
    // state; Paused/Halted/terminal need no reconciliation.
    if run_state.status != state::RunStatus::Running {
        return None;
    }

    // A live node means the run can still advance organically — never reconcile
    // under it. An item of a collection may be at work while its node reads another
    // one, already ended: the laps are read too (CORE-644).
    let has_live_node = run_state.nodes.values().any(|n| n.status.can_progress());
    if has_live_node || !run_state.laps_at_work().is_empty() {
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
    if !ready.is_empty() {
        if idle_secs.is_some_and(|s| s >= SPAWN_STALL_GRACE_SECS) {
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

    // The scheduler can still seed a loop — not a stall.
    if !loop_seed.is_empty() {
        return None;
    }

    // Laps of an open collection region that were never started: the barrier can
    // never fire, so `should_complete_run` can never complete the run, and nothing
    // will ever mark a node `Stale` (the liveness sweep only inspects live tmux
    // sessions, and there are none).
    //
    // Deliberately NOT folded into the `open_region` arm below: an open loop/foreach
    // is deferred because the Pipeline Manager can unstick it by id, whereas nothing
    // re-proposes a missing lap — deferring here would be a silent stall. Same idle
    // grace as the arm above, so a fan-out burst caught mid-flight is never mistaken
    // for a wedge.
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
        if idle_secs.is_some_and(|s| s >= SPAWN_STALL_GRACE_SECS) {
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
        let being_stopped = blocked.iter().any(|item| item.stopped)
            && idle_secs.is_none_or(|s| s < SPAWN_STALL_GRACE_SECS);
        if being_stopped {
            return None;
        }
        let names: Vec<String> = blocked
            .iter()
            .map(|item| format!("{} item {}", item.node_id, item.lap))
            .collect();
        return Some(blocked_behind(&names.join(", ")));
    }

    // An open (not-`done`) region of ANY kind is the Pipeline Manager's domain: an
    // exhausted-unrouted region is surfaced as a Halt to be routed by id. Never
    // auto-fail under one — that would steal the manager's recovery path, and the
    // event-driven Halt is not re-derivable from this cold projection.
    //
    // **Exhaustive by construction**: `has_open_region` iterates every
    // `RegionStateKind`, so a new region-state map on `RunState` becomes a variant
    // `RegionStateKind::open_ids` must classify or fail to compile. A future region
    // kind can therefore never silently fall through to the blocker scan below.
    if run_state.has_open_region() {
        return None;
    }

    // All nodes Completed is `maybe_complete_run`'s success case — don't steal it.
    let pipeline_node_ids: Vec<String> = pipeline.nodes.iter().map(|n| n.id.clone()).collect();
    if run_state.all_nodes_completed(&pipeline_node_ids) {
        return None;
    }

    // Fail-fast only on a CONCRETE blocker: a node in a terminal but non-Completed
    // state whose downstream can never be scheduled. Without one there is no cause
    // to attribute, so defer rather than guess.
    let mut blockers: Vec<&str> = run_state
        .nodes
        .values()
        .filter(|n| {
            matches!(
                n.status,
                state::NodeStatus::Failed | state::NodeStatus::Stale | state::NodeStatus::Stopped
            )
        })
        .map(|n| n.node_id.as_str())
        .collect();
    if blockers.is_empty() {
        return None;
    }
    blockers.sort_unstable();

    Some(blocked_behind(&blockers.join(", ")))
}

fn blocked_behind(blockers: &str) -> String {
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
    use std::collections::HashMap;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::domain::graph_text;
    use crate::domain::journal::run;

    /// What is said of the Run of `journal`, `idle` seconds after its last event.
    fn stalled(graph: &str, journal: &str, idle: Option<i64>) -> String {
        let pipeline = graph_text::pipeline(graph).to_string();
        let pipeline = pipeline::parse_pipeline(&pipeline).unwrap().pipeline;
        let run = run(journal);
        let ready = scheduler_dispatcher::compute_ready_to_spawn(&pipeline, &run);
        let loops = scheduler::seed_pending_loops(&pipeline, &run, &HashMap::new());
        run_stall_reason(&pipeline, &run, &ready, &loops, idle).unwrap_or_else(|| "-".into())
    }

    const PAIR: &str = "start -> a\nstart -> b\na -> c\nb -> c\nc -> end";

    /// Left open: a Run with nothing left to start that has been silent for long and where nothing failed.
    #[test]
    fn a_run_is_stalled_when_nothing_runs_and_nothing_will() {
        let long = Some(100_000);
        for (journal, idle, expected) in [
            ("", Some(119), "-"),
            ("", None, "-"),
            (
                "",
                Some(120),
                "run_stalled: ready node(s) never driven — no live node, idle 120s (silent \
                 spawn-abort, #279): a, b",
            ),
            ("> node_started a#1", long, "-"),
            (
                "> node_started a#1\n> node_awaiting_user a#1 {\"cause\": \"declared\"}",
                long,
                "-",
            ),
            ("> run_paused", long, "-"),
            ("> run_failed", long, "-"),
            (
                "> node_started a#1\n> node_started b#1\n> node_failed b#1\n> node_stopped a#1",
                Some(0),
                "run_stalled: no live node and nothing schedulable; blocked behind: a, b",
            ),
            (
                "> node_started a#1\n> node_failed a#1\n> node_waiting b#1",
                long,
                "-",
            ),
            (
                "> node_started a#1\n> node_completed a#1\n> node_started b#1\n> node_completed b#1\n\
                 > node_started c#1\n> node_completed c#1",
                Some(0),
                "-",
            ),
        ] {
            let journal = format!("> run_started\n{journal}");
            assert_eq!(
                stalled(PAIR, &journal, idle),
                expected,
                "{journal} {idle:?}"
            );
        }
    }

    /// The box of a Run may take minutes to build, and says nothing while it does.
    #[test]
    fn a_run_whose_sandbox_never_comes_up_is_stalled_much_later() {
        let started = |then: &str, idle| {
            let journal = format!("> run_started {{\"sandbox\": \"full\"}}\n{then}");
            stalled(PAIR, &journal, idle)
        };
        let preparing = "> sandbox_prep_started";
        assert_eq!(started(preparing, Some(899)), "-");
        assert_eq!(started(preparing, None), "-");
        assert_eq!(
            started(preparing, Some(900)),
            "run_stalled: sandbox prep for run run-1 (profile `full`) is still in progress: its \
             container is not up, so no session can be launched yet; idle 900s past the 900s \
             sandbox-prep grace — the preparation task is gone and nothing will re-drive this run \
             (#445)"
        );
        let ready = "> sandbox_prep_started\n> sandbox_prep_ready";
        assert!(started(ready, Some(120)).starts_with("run_stalled: ready node(s) never driven"));
    }

    /// The laps of a collection all start at once: one that did not never will. Once they have all
    /// started, the one that ended without its result holds the Run.
    #[test]
    fn a_collection_with_laps_that_never_started_is_stalled() {
        let graph = "start -> list\nlist -> work\nwork -> end\n\
                     loop {\"id\": \"fan\", \"kind\": \"collection\", \"members\": [\"work\"], \"over\": \"items\"}";
        let one_of_three = "> run_started\n> node_started list#1\n> node_completed list#1\n\
             > collection_started {\"region_id\": \"fan\", \"entry\": \"work\", \"members\": [\"work\"], \"total_items\": 3}\n\
             > node_started work#1\n> node_completed work#1";
        assert_eq!(stalled(graph, one_of_three, Some(119)), "-");
        assert_eq!(
            stalled(graph, one_of_three, Some(120)),
            "run_stalled: collection region lap(s) never started — no live node, idle 120s; the \
             barrier can never fire (#453): fan#2/3, fan#3/3"
        );
        let all = format!(
            "{one_of_three}\n> node_started work#2\n> node_completed work#2\n> node_started work#3\n\
             > node_failed work#3"
        );
        assert_eq!(
            stalled(graph, &all, Some(120)),
            "run_stalled: no live node and nothing schedulable; blocked behind: work item 3"
        );
    }

    /// An item that ended without its result holds its collection, once the others have ended: the
    /// barrier waits for it, and only a person starts it again (CORE-644).
    #[test]
    fn an_item_without_its_result_stalls_its_collection() {
        let graph = "start -> list\nlist -> work\nwork -> end\n\
                     loop {\"id\": \"fan\", \"kind\": \"collection\", \"members\": [\"work\"], \"over\": \"items\"}";
        let items = |ends: &[&str]| {
            let count = ends.len();
            let mut log = format!(
                "> run_started\n> node_started list#1\n> node_completed list#1\n\
                 > collection_started {{\"region_id\": \"fan\", \"entry\": \"work\", \"members\": [\"work\"], \"total_items\": {count}}}"
            );
            for item in 1..=count {
                log += &format!("\n> node_started work#{item}");
            }
            // `end work#item`, in the order the items end: the node reads the last one.
            for end in ends.iter().filter(|end| !end.is_empty()) {
                log += &format!("\n> node_{end}");
            }
            log
        };
        let blocked = |names: &str| {
            format!("run_stalled: no live node and nothing schedulable; blocked behind: {names}")
        };
        let long = Some(100_000);
        for (ends, idle, expected) in [
            // The node reads completed, then failed.
            (
                ["failed work#2", "completed work#1", "completed work#3"],
                Some(0),
                blocked("work item 2"),
            ),
            (
                ["completed work#1", "completed work#3", "failed work#2"],
                Some(0),
                blocked("work item 2"),
            ),
            (
                ["failed work#1", "failed work#3", "completed work#2"],
                Some(0),
                blocked("work item 1, work item 3"),
            ),
            (
                ["completed work#1", "stale work#2", "completed work#3"],
                Some(0),
                blocked("work item 2"),
            ),
            // One still works, whatever its node reads.
            (["failed work#2", "completed work#1", ""], long, "-".into()),
            (["completed work#1", "failed work#2", ""], long, "-".into()),
            // A Retry stops the item at work before it takes it out: read in between, nothing is wrong.
            (
                ["completed work#1", "failed work#3", "stopped work#2"],
                Some(SPAWN_STALL_GRACE_SECS - 1),
                "-".into(),
            ),
            (
                ["completed work#1", "completed work#3", "stopped work#2"],
                None,
                "-".into(),
            ),
            (
                ["completed work#1", "completed work#3", "stopped work#2"],
                Some(SPAWN_STALL_GRACE_SECS),
                blocked("work item 2"),
            ),
            (
                ["completed work#1", "failed work#3", "stopped work#2"],
                Some(SPAWN_STALL_GRACE_SECS),
                blocked("work item 2, work item 3"),
            ),
        ] {
            let log = items(&ends);
            assert_eq!(stalled(graph, &log, idle), expected, "{log} {idle:?}");
        }
    }
}
