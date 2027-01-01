//! Admission control for the global concurrent-NodeRun-session cap.
//!
//! PDO bounds the number of live NodeRun (Claude Code) tmux sessions
//! running at once — the resource that actually collapses under load (the
//! tmux-server collapse from closed #78). The cap is enforced *per node-session
//! spawn*, not per Run: a Run is admitted immediately, but each of its nodes
//! must win an admission slot before its session is spawned. A node that cannot
//! get a slot enters the `waiting` state and is spawned once a slot frees. The
//! items of a collection each win, or wait for, a slot of their own.
//!
//! Pipeline Manager sessions are deliberately *not* counted (they are light,
//! one per Run, and counting them risks a soft-deadlock where N managers
//! saturate the budget with no slot left for real work).
//!
//! This module is pure: it makes the decision and counts live sessions from
//! projected run state. The dispatcher owns the side effects (spawning,
//! emitting the `waiting` event).

use crate::domain::state::{LapAtWork, NodeStatus, RunState};

/// Env var that overrides the global session cap. Default: [`DEFAULT_SESSION_CAP`].
///
/// The instance-wide settings page that will own this value is #129 (out of
/// scope here); v1 reads it from a default constant or this env var.
pub const SESSION_CAP_ENV: &str = "PDO_SESSION_CAP";

/// Default global cap on concurrent NodeRun sessions.
///
/// Kept below the ~30-session point where the tmux server was observed to
/// collapse (#77/#78), leaving headroom for the per-Run manager sessions that
/// are exempt from the cap. 20 trades more parallelism for a slimmer margin —
/// on a memory-constrained box, lower it via `PDO_SESSION_CAP`.
pub const DEFAULT_SESSION_CAP: usize = 20;

/// Whether a new NodeRun session may be admitted given the current count of
/// live sessions and the configured cap.
pub fn can_admit(live_sessions: usize, cap: usize) -> bool {
    live_sessions < cap
}

/// The global session cap, resolving `stored → env → default` (#129,
/// ADR-0015).
///
/// `stored` is the instance-wide setting persisted via the settings page (or
/// `None` when unset), `env` what [`SESSION_CAP_ENV`] says (read by the
/// adapter, parsed by [`parse_cap`]). A stored value `>= 1` wins; otherwise the
/// env value (if a positive integer) applies; otherwise
/// [`DEFAULT_SESSION_CAP`]. A zero stored or env value is ignored — a cap of 0
/// would deadlock every Run (`can_admit` = `live < cap`).
pub fn resolve_cap(stored: Option<usize>, env: Option<usize>) -> usize {
    stored
        .filter(|&n| n >= 1)
        .or(env.filter(|&n| n >= 1))
        .unwrap_or(DEFAULT_SESSION_CAP)
}

/// A cap as [`SESSION_CAP_ENV`] spells it: `None` when unparseable or zero (a
/// 0 cap would deadlock).
pub fn parse_cap(raw: &str) -> Option<usize> {
    raw.parse::<usize>().ok().filter(|&n| n > 0)
}

/// Count the live NodeRun sessions across all known runs: one per lap at work,
/// so one per item of a collection, which runs several laps of one node at once
/// (CORE-675).
///
/// Only nodes belonging to a *live* Run ([`RunStatus::is_live`]:
/// `Running`/`AwaitingUser`/`Paused`) are counted. A terminal Run
/// (`Completed`/`Failed`/`Halted`/`Archived`) spawns no new work, so a node it
/// still projects as session-holding is a projection artifact — its tmux
/// session has been (or is about to be) reaped — and must not consume an
/// admission slot. Counting such phantoms permanently leaked a slot from the
/// global cap (#215).
///
/// `AwaitingUser` still counts: an interactive node keeps its tmux session
/// attachable indefinitely.
///
/// Pipeline Manager sessions are not represented as nodes in the run state, so
/// they are excluded by construction.
///
/// The cap bounds the **daemon's machine** (CORE-527): the nodes of a Run
/// assigned to a provided Runner run elsewhere, bounded by their provider, and
/// are not counted ([`runs_on_daemon_machine`]); neither is the Agent de
/// support ([`under_the_cap`]).
pub fn count_live_node_sessions<'a>(runs: impl IntoIterator<Item = &'a RunState>) -> usize {
    count_live_node_sessions_excluding(runs, None)
}

/// The one node-session slot a spawn is **taking back**, and must therefore not be
/// counted against itself (#489-C).
///
/// The key is the full triple. `(node_id, iter)` alone is an over-admission bug:
/// the count is global across Runs while node ids are local to a pipeline, so two
/// concurrent Runs of the same pipeline both carry an `implementer` at `iter 1` —
/// and a Run-blind exclusion would discount the *other* Run's live session, letting
/// the cap be exceeded. That is the very collapse this module exists to prevent.
pub struct SlotExclusion<'a> {
    pub run_id: &'a str,
    pub node_id: &'a str,
    pub iter: i64,
}

/// [`count_live_node_sessions`], minus at most one slot (#489-C).
///
/// The exclusion applies only when that exact `(run_id, node_id, iter)` is
/// **currently session-holding**. Without that condition it would be a free `+1`
/// on any spawn of a non-live iteration, which would raise the effective cap.
pub fn count_live_node_sessions_excluding<'a>(
    runs: impl IntoIterator<Item = &'a RunState>,
    exclude: Option<SlotExclusion<'_>>,
) -> usize {
    let is_self = |run: &RunState, lap: &LapAtWork| {
        exclude.as_ref().is_some_and(|x| {
            x.run_id == run.run_id && x.node_id == lap.node_id && x.iter == lap.iter
        })
    };
    runs.into_iter()
        .filter(|run| run.status.is_live() && under_the_cap(run))
        .map(|run| {
            let nodes = run.nodes.values();
            nodes
                // ADR-0133: a node set aside gave its session back with its place.
                .filter(|node| !node.set_aside)
                .flat_map(|node| node.laps_at_work())
                .filter(|lap| !is_self(run, lap))
                .count()
        })
        .sum()
}

/// Whether the node sessions of `run` run on the daemon's machine, and so
/// fall under the session cap (CORE-527): a Run on the embedded Runner (no
/// Affectation to a provided Runner) does, a Run assigned to a provided Runner
/// does not — its provider bounds that machine itself.
pub fn runs_on_daemon_machine(run: &RunState) -> bool {
    run.affectation.runner.is_none()
}

/// Whether the node sessions of `run` count for the session cap, and wait for
/// a slot of it: those of the daemon's machine, but the Agent de support, which
/// holds no place anywhere and opens on a full instance.
pub fn under_the_cap(run: &RunState) -> bool {
    runs_on_daemon_machine(run) && !run.holds_no_place()
}

/// Whether a node in the given status is currently holding a NodeRun tmux
/// session (and therefore consuming an admission slot).
///
/// `pub` so boot recovery can reuse the canonical "session-holding"
/// definition when reconciling dangling nodes of terminal runs (#215).
pub fn node_holds_session(status: &NodeStatus) -> bool {
    status.holds_session()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::state::{NodeState, RunStatus};

    fn run_with_nodes(run_id: &str, statuses: &[(&str, NodeStatus)]) -> RunState {
        let mut run = RunState::new(run_id.into(), "test".into());
        for (id, status) in statuses {
            run.nodes.insert(
                (*id).into(),
                NodeState {
                    missing_skills: Vec::new(),
                    skipped_skills: Vec::new(),
                    declared_env: Vec::new(),
                    agent: None,
                    skills: None,
                    isolated_worktree: None,
                    harness: None,
                    cost: None,
                    node_id: (*id).into(),
                    status: status.clone(),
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
        }
        run
    }

    #[test]
    fn counts_only_running_and_awaiting_nodes_as_live_sessions() {
        let run = run_with_nodes(
            "r1",
            &[
                ("a", NodeStatus::Running),
                ("b", NodeStatus::AwaitingUser),
                ("c", NodeStatus::Pending),
                ("d", NodeStatus::Completed),
                ("e", NodeStatus::Failed),
            ],
        );
        assert_eq!(count_live_node_sessions([&run]), 2);
    }

    #[test]
    fn sums_live_sessions_across_multiple_runs() {
        let r1 = run_with_nodes("r1", &[("a", NodeStatus::Running)]);
        let r2 = run_with_nodes(
            "r2",
            &[("b", NodeStatus::Running), ("c", NodeStatus::AwaitingUser)],
        );
        assert_eq!(count_live_node_sessions([&r1, &r2]), 3);
    }

    #[test]
    fn excludes_archived_runs_from_the_count() {
        let mut archived = run_with_nodes("r1", &[("a", NodeStatus::Running)]);
        archived.status = RunStatus::Archived;
        let live = run_with_nodes("r2", &[("b", NodeStatus::Running)]);
        assert_eq!(count_live_node_sessions([&archived, &live]), 1);
    }

    #[test]
    fn excludes_failed_run_with_a_running_node() {
        // #215: a run fails (fail-fast) but a sibling node is still projected
        // Running for a window. Its phantom session must not leak a slot.
        let mut failed = run_with_nodes("r1", &[("a", NodeStatus::Running)]);
        failed.status = RunStatus::Failed;
        assert_eq!(count_live_node_sessions([&failed]), 0);
    }

    #[test]
    fn excludes_completed_run_with_an_awaiting_user_node() {
        // #215: an interactive node left AwaitingUser inside a Completed run is
        // a projection artifact, not a live session.
        let mut completed = run_with_nodes("r1", &[("a", NodeStatus::AwaitingUser)]);
        completed.status = RunStatus::Completed;
        assert_eq!(count_live_node_sessions([&completed]), 0);
    }

    #[test]
    fn excludes_halted_run_with_a_running_node() {
        // #215: Halted is terminal-but-resumable; while halted it holds no live
        // session, so its nodes do not count.
        let mut halted = run_with_nodes("r1", &[("a", NodeStatus::Running)]);
        halted.status = RunStatus::Halted;
        assert_eq!(count_live_node_sessions([&halted]), 0);
    }

    #[test]
    fn excludes_skipped_run_with_a_running_node() {
        // #245: a graceful no-op (Skipped) is terminal; a node still projected
        // Running inside it is a phantom and must not consume an admission slot.
        let mut skipped = run_with_nodes("r1", &[("a", NodeStatus::Running)]);
        skipped.status = RunStatus::Skipped;
        assert_eq!(count_live_node_sessions([&skipped]), 0);
    }

    #[test]
    fn counts_a_running_node_in_a_paused_run() {
        // Regression guard: Paused is *live*, not terminal. Don't over-exclude
        // it — a paused run's Running node still holds its session and slot.
        let mut paused = run_with_nodes("r1", &[("a", NodeStatus::Running)]);
        paused.status = RunStatus::Paused;
        assert_eq!(count_live_node_sessions([&paused]), 1);
    }

    #[test]
    fn a_waiting_node_holds_no_session() {
        // A node throttled into `waiting` has not spawned a tmux session yet,
        // so it must not consume an admission slot.
        let run = run_with_nodes(
            "r1",
            &[("a", NodeStatus::Running), ("b", NodeStatus::Waiting)],
        );
        assert_eq!(count_live_node_sessions([&run]), 1);
    }

    /// CORE-527: the cap bounds the daemon's machine; the nodes of a Run on a
    /// provided Runner run elsewhere and take no slot.
    #[test]
    fn a_run_on_a_provided_runner_takes_no_slot() {
        let mut remote = run_with_nodes(
            "remote",
            &[("a", NodeStatus::Running), ("b", NodeStatus::AwaitingUser)],
        );
        remote.affectation.runner = Some("vm-1".into());
        let embedded = run_with_nodes("embedded", &[("c", NodeStatus::Running)]);
        assert!(!runs_on_daemon_machine(&remote));
        assert!(runs_on_daemon_machine(&embedded));
        assert_eq!(count_live_node_sessions([&remote, &embedded]), 1);
    }

    #[test]
    fn the_cap_resolves_stored_then_env_then_default() {
        assert_eq!(resolve_cap(None, None), DEFAULT_SESSION_CAP);
        assert_eq!(resolve_cap(None, Some(3)), 3);
        // Stored wins over env.
        assert_eq!(resolve_cap(Some(30), Some(9)), 30);
        // A zero stored value is ignored → falls through to env.
        assert_eq!(resolve_cap(Some(0), Some(9)), 9);
        assert_eq!(resolve_cap(Some(5), None), 5);
        // Garbage and zero are ignored (a 0 cap would deadlock every Run).
        assert_eq!(parse_cap("not-a-number"), None);
        assert_eq!(parse_cap("0"), None);
        assert_eq!(parse_cap("7"), Some(7));
    }

    fn run_with_node_at_iter(
        run_id: &str,
        node_id: &str,
        status: NodeStatus,
        iter: i64,
    ) -> RunState {
        let mut run = run_with_nodes(run_id, &[(node_id, status)]);
        run.nodes.get_mut(node_id).unwrap().iter = iter;
        run
    }

    /// The bug: a `restart_node` kills its own session, re-spawns the same
    /// iteration, and appends no lifecycle event in between — so the node still
    /// projects `Running` and, at `live == cap`, the restart is throttled against
    /// itself. Deterministically, and for good.
    #[test]
    fn the_slot_a_spawn_is_taking_back_is_not_counted_against_it() {
        let run = run_with_node_at_iter("r1", "impl", NodeStatus::Running, 1);
        assert_eq!(count_live_node_sessions([&run]), 1);
        assert_eq!(
            count_live_node_sessions_excluding(
                [&run],
                Some(SlotExclusion {
                    run_id: "r1",
                    node_id: "impl",
                    iter: 1,
                })
            ),
            0
        );
    }

    /// The over-admission bug the full triple closes: a `(node_id, iter)` key would
    /// discount the OTHER Run's live session and let the cap be exceeded.
    #[test]
    fn the_exclusion_never_discounts_another_runs_session() {
        let a = run_with_node_at_iter("run-a", "implementer", NodeStatus::Running, 1);
        let b = run_with_node_at_iter("run-b", "implementer", NodeStatus::Running, 1);
        assert_eq!(count_live_node_sessions([&a, &b]), 2);
        assert_eq!(
            count_live_node_sessions_excluding(
                [&a, &b],
                Some(SlotExclusion {
                    run_id: "run-b",
                    node_id: "implementer",
                    iter: 1,
                })
            ),
            1,
            "only run-b's own slot comes off the count"
        );
    }

    /// Without the `iter` condition the exclusion would be a free `+1` on any
    /// restart of a non-live iteration, i.e. a silent cap raise.
    #[test]
    fn the_exclusion_only_bites_on_the_live_iteration() {
        let run = run_with_node_at_iter("r1", "impl", NodeStatus::Running, 2);
        assert_eq!(
            count_live_node_sessions_excluding(
                [&run],
                Some(SlotExclusion {
                    run_id: "r1",
                    node_id: "impl",
                    iter: 1,
                })
            ),
            1,
            "iter 1 is not the live iteration: nothing to take back"
        );
    }

    /// A `Waiting` node holds no session: the exclusion must not conjure a slot.
    #[test]
    fn excluding_a_session_less_node_changes_nothing() {
        let run = run_with_node_at_iter("r1", "impl", NodeStatus::Waiting, 1);
        assert_eq!(count_live_node_sessions([&run]), 0);
        assert_eq!(
            count_live_node_sessions_excluding(
                [&run],
                Some(SlotExclusion {
                    run_id: "r1",
                    node_id: "impl",
                    iter: 1,
                })
            ),
            0
        );
    }

    /// `None` is byte-for-byte the historical count: `GET /sessions` and other
    /// observability readers must report the TRUE count.
    #[test]
    fn no_exclusion_is_the_historical_count() {
        let r1 = run_with_nodes("r1", &[("a", NodeStatus::Running)]);
        let r2 = run_with_nodes(
            "r2",
            &[("b", NodeStatus::Running), ("c", NodeStatus::AwaitingUser)],
        );
        assert_eq!(
            count_live_node_sessions_excluding([&r1, &r2], None),
            count_live_node_sessions([&r1, &r2])
        );
    }

    #[test]
    fn admits_while_a_free_slot_remains() {
        assert!(can_admit(7, 10));
    }

    #[test]
    fn rejects_once_the_cap_is_reached() {
        assert!(!can_admit(10, 10));
    }

    #[test]
    fn admits_the_session_that_fills_the_last_slot() {
        assert!(can_admit(9, 10));
    }
}
