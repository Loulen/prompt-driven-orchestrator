//! Admission control for the global concurrent-NodeRun-session cap.
//!
//! PDO bounds the number of live NodeRun (Claude Code) tmux sessions
//! running at once — the resource that actually collapses under load (the
//! tmux-server collapse from closed #78). The cap is enforced *per node-session
//! spawn*, not per Run: a Run is admitted immediately, but each of its nodes
//! must win an admission slot before its session is spawned. A node that cannot
//! get a slot enters the `waiting` state and is spawned once a slot frees.
//!
//! Pipeline Manager sessions are deliberately *not* counted (they are light,
//! one per Run, and counting them risks a soft-deadlock where N managers
//! saturate the budget with no slot left for real work).
//!
//! This module is pure: it makes the decision and counts live sessions from
//! projected run state. The dispatcher owns the side effects (spawning,
//! emitting the `waiting` event).

use crate::domain::state::{NodeStatus, RunState};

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

/// Count the live NodeRun sessions across all known runs.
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
/// are not counted ([`runs_on_daemon_machine`]).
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
    let mut live = 0;
    for run in runs {
        if !run.status.is_live() || !runs_on_daemon_machine(run) {
            continue;
        }
        for node in run.nodes.values() {
            // ADR-0133: a node set aside gave its session back with its place.
            if node.set_aside {
                continue;
            }
            let is_self = |iter: i64| {
                exclude.as_ref().is_some_and(|x| {
                    x.run_id == run.run_id && x.node_id == node.node_id && x.iter == iter
                })
            };
            // One item of a collection died, another works on: the node reads
            // `interrupted` and still counts for one, as it did before.
            let counts = if node.status == NodeStatus::Interrupted {
                node.laps_at_work().iter().any(|lap| !is_self(lap.iter))
            } else {
                node_holds_session(&node.status) && !is_self(node.iter)
            };
            if counts {
                live += 1;
            }
        }
    }
    live
}

/// Whether the node sessions of `run` run on the daemon's machine, and so
/// fall under the session cap (CORE-527): a Run on the embedded Runner (no
/// Affectation to a provided Runner) does, a Run assigned to a provided Runner
/// does not — its provider bounds that machine itself.
pub fn runs_on_daemon_machine(run: &RunState) -> bool {
    run.affectation.runner.is_none()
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
    use crate::domain::journal;
    use pretty_assertions::assert_eq;

    fn run(id: &str, events: &str) -> RunState {
        let mut run = journal::run(&format!("> run_started\n{events}"));
        run.run_id = id.into();
        run
    }

    /// A slot is a session that lives on this machine.
    #[test]
    fn what_takes_a_slot() {
        let two = "> node_started a#1\n> node_started b#1\n";
        for (events, slots) in [
            // The node.
            ("> node_waiting a#1", 0),
            (two, 2),
            ("> node_started a#1\n> node_completed a#1", 0),
            ("> node_started a#1\n> node_failed a#1", 0),
            // The Run: once it ended, a node still said to run is a phantom (#215, #245).
            (&format!("{two}> run_paused"), 2),
            (&format!("{two}> run_completed"), 0),
            (&format!("{two}> run_failed"), 0),
            (&format!("{two}> run_halted"), 0),
            (&format!("{two}> run_skipped"), 0),
            (&format!("{two}> run_archived"), 0),
        ] {
            assert_eq!(
                count_live_node_sessions([&run("r", events)]),
                slots,
                "{events}"
            );
        }
        let here = run("here", two);
        let mut waits_for_its_user = run("asks", two);
        waits_for_its_user.nodes.get_mut("a").unwrap().status = NodeStatus::AwaitingUser;
        let mut set_aside = run("aside", two);
        set_aside.nodes.get_mut("a").unwrap().set_aside = true;
        let mut on_a_runner = run("away", two);
        on_a_runner.affectation.runner = Some("vm-1".into());
        assert_eq!(count_live_node_sessions([&waits_for_its_user]), 2);
        assert_eq!(count_live_node_sessions([&set_aside]), 1);
        assert_eq!(count_live_node_sessions([&on_a_runner]), 0);
        let all = [&here, &waits_for_its_user, &set_aside, &on_a_runner];
        assert_eq!(count_live_node_sessions(all), 5);
    }

    /// A node that restarts does not wait for the slot it gives back (#489). The slot of the same
    /// node in another Run, or of a lap that no longer lives, stays counted.
    #[test]
    fn a_spawn_takes_back_its_own_slot() {
        let lap_2 = "> node_started impl#1\n> node_completed impl#1\n> node_started impl#2";
        let runs = [
            run("r1", &format!("{lap_2}\n> node_waiting next#1")),
            run("r2", lap_2),
        ];
        for (run_id, node_id, iter, slots) in [
            ("r1", "impl", 2, 1),
            ("r1", "impl", 1, 2),
            ("r1", "next", 1, 2),
            ("r3", "impl", 2, 2),
        ] {
            let own = SlotExclusion {
                run_id,
                node_id,
                iter,
            };
            let count = count_live_node_sessions_excluding(&runs, Some(own));
            assert_eq!(count, slots, "{run_id} {node_id}#{iter}");
        }
    }

    /// The setting, then the environment, then the default. A cap of 0 would block every Run.
    #[test]
    fn the_cap() {
        for (stored, env, cap) in [
            (None, None, DEFAULT_SESSION_CAP),
            (None, Some("3"), 3),
            (Some(30), Some("9"), 30),
            (Some(1), None, 1),
            (Some(0), Some("9"), 9),
            (Some(0), Some("0"), DEFAULT_SESSION_CAP),
            (None, Some("many"), DEFAULT_SESSION_CAP),
        ] {
            assert_eq!(
                resolve_cap(stored, env.and_then(parse_cap)),
                cap,
                "{stored:?} {env:?}"
            );
        }
        assert_eq!(
            [9, 10, 11].map(|live| can_admit(live, 10)),
            [true, false, false]
        );
    }
}
