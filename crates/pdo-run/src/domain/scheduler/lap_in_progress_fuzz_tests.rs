//! The rule of the lap in progress, over random loops and random orders of
//! completion: no node starts before a feeder of its lap, and no Run goes quiet
//! while a node still has to start. Deterministic: the seed is the case.

use super::lap_play_tests::{play, Play};
use super::*;

struct Dice(u64);

impl Dice {
    /// A number below `n` (xorshift).
    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 16) % n as u64) as usize
    }
}

type Edge = (&'static str, &'static str, &'static str);

const MEMBERS: [&str; 6] = ["a", "b", "c", "d", "e", "f"];

/// A loop of 3 to 6 members, forward edges at random (some conditional), the
/// last member closing it; maybe a second back-edge, `y` outside the loop and
/// feeding it, and `z` after the loop, fed by up to three nodes.
fn random_loop(dice: &mut Dice) -> (Vec<Edge>, usize) {
    let n = 3 + dice.roll(4);
    let when = |dice: &mut Dice| if dice.roll(3) == 0 { "GO" } else { "" };
    let mut edges: Vec<Edge> = vec![("start", "a", "")];
    let mut add = |edge: Edge| {
        if !edges.iter().any(|e| (e.0, e.1) == (edge.0, edge.1)) {
            edges.push(edge);
        }
    };
    for t in 1..n {
        for _ in 0..1 + dice.roll(2) {
            let from = MEMBERS[dice.roll(t)];
            add((from, MEMBERS[t], when(dice)));
        }
    }
    let last = MEMBERS[n - 1];
    add((last, "a", "FAIL"));
    if dice.roll(3) == 0 {
        add((MEMBERS[n - 2], "a", "FAIL"));
    }
    if dice.roll(2) == 0 {
        add((last, "end", "PASS"));
    } else {
        add((last, "z", "PASS"));
        add(("z", "end", ""));
        for _ in 0..dice.roll(3) {
            add((MEMBERS[dice.roll(n)], "z", when(dice)));
        }
        if dice.roll(2) == 0 {
            add(("start", "y", ""));
            // Always: a node after the loop that a last conditional feeder ends
            // without firing into is not this rule's.
            add(("y", "z", ""));
        }
    }
    if dice.roll(4) == 0 && n > 3 {
        // An edge back inside the lap.
        let to = 1 + dice.roll(n - 2);
        add((MEMBERS[to + 1 + dice.roll(n - 1 - to)], MEMBERS[to], "GO"));
    }
    if dice.roll(4) == 0 {
        add(("start", "y", ""));
        add(("y", MEMBERS[1 + dice.roll(n - 1)], when(dice)));
    }
    (edges, n)
}

fn iter_of(p: &Play, id: &str) -> i64 {
    p.run.nodes.get(id).map_or(0, |n| n.iter)
}

/// Something the quiet Run `p` still has to start: a member an edge of a
/// lap it did not run fired into, or the node after the loop. The latter only once an
/// edge of that lap left the loop or closed it, and unless a member that closed
/// an earlier lap did not run this one: its old back-edge still says the loop
/// goes on, so the Run stays undecided (CORE-646), whatever its joins do.
fn forgotten(p: &Play, edges: &[Edge], n: usize) -> Option<String> {
    let lap = iter_of(p, "a");
    let member = |id: &str| MEMBERS[..n].contains(&id);
    let fired = |(from, _, when): &Edge| {
        p.run.nodes.get(*from).is_some_and(|x| !x.pruned)
            && (when.is_empty()
                || p.fields
                    .get(*from)
                    .is_some_and(|f| f["verdict"].as_str() == Some(*when)))
    };
    let of_the_lap = |e: &&Edge| member(e.0) && iter_of(p, e.0) == lap && fired(e);
    let decided = edges
        .iter()
        .filter(of_the_lap)
        .any(|e| e.1 == "a" || !member(e.1));
    let gate_behind = edges
        .iter()
        .any(|e| e.1 == "a" && member(e.0) && iter_of(p, e.0) < lap && fired(e));
    // An untaken branch that holds a cycle never reads dead (`is_node_dead`).
    let inner_cycle = edges
        .iter()
        .any(|e| member(e.0) && member(e.1) && e.1 != "a" && e.0 > e.1);
    let missing = edges.iter().find(|e| {
        let (from, to) = (e.0, e.1);
        if member(to) && to != "a" {
            let behind = member(from) && iter_of(p, to) < iter_of(p, from);
            let can_run = iter_of(p, to) == 0 || graph_resolver::reaches(&p.pipeline, to, from);
            fired(e) && behind && can_run
        } else {
            to == "z"
                && decided
                && !gate_behind
                && !inner_cycle
                && fired(e)
                && !p.run.nodes.contains_key("z")
        }
    });
    missing.map(|(from, to, _)| format!("{from} -> {to}"))
}

/// Is there a way `from -> to` that does not start another lap?
fn leads_to(edges: &[Edge], from: &str, to: &str) -> bool {
    let mut seen = vec![from];
    let mut next = 0;
    while next < seen.len() {
        let after = edges.iter().filter(|e| e.0 == seen[next] && e.1 != "a");
        let fresh: Vec<&str> = after.map(|e| e.1).filter(|t| !seen.contains(t)).collect();
        seen.extend(fresh);
        next += 1;
    }
    seen.contains(&to)
}

/// The feeder `start` (`c2`: `c` at lap 2) did not wait for, or the node that
/// did not wait for it: `before` were at work when it started, `log` started
/// with it, `started` had started already. A node that ran waits only for one it
/// leads to: another never runs it again.
fn not_waited_for(
    pipeline: &PipelineDef,
    start: &str,
    edges: &[Edge],
    n: usize,
    (before, log, started): (&[(String, i64)], &[String], &[String]),
) -> Option<String> {
    let member = |id: &str| MEMBERS[..n].contains(&id);
    let (who, lap) = start.split_at(1);
    if who == "a" {
        return None;
    }
    let at_most: i64 = if who == "z" {
        i64::MAX
    } else {
        lap.parse().unwrap()
    };
    let first = !started.iter().any(|l| l.starts_with(who));
    let runs_it = |from: &str| first || graph_resolver::reaches(pipeline, who, from);
    let feeder = |from: &str| {
        before
            .iter()
            .any(|(id, iter)| id == from && *iter <= at_most)
            || (who == "z" && from != "a" && log.iter().any(|l| l.starts_with(from)))
    };
    let early = edges.iter().find(|(from, to, when)| {
        // Two nodes that lead to each other inside the lap: a conditional edge is
        // no precondition, and either may send the other back to work.
        let mutual = member(to) && leads_to(edges, to, from);
        let guarded = !when.is_empty();
        let not_waited =
            *to == who && member(from) && feeder(from) && runs_it(from) && !(mutual && guarded);
        let overtaken = *from == who && *to != "a" && member(to) && !mutual;
        not_waited || (overtaken && started.contains(&format!("{to}{lap}")))
    });
    early.map(|edge| format!("{start} against {edge:?}"))
}

/// Plays the loop of `seed` to its end; what went wrong, if anything did.
fn broken_rule(seed: u64) -> Option<String> {
    let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    dice.roll(2);
    let (edges, n) = random_loop(&mut dice);
    let max_iter = 2 + dice.roll(2) as i64;
    let mut p = play(&edges, &MEMBERS[..n], max_iter, &[]);
    let mut trace: Vec<String> = Vec::new();
    let mut started = p.log.clone();
    let mut broken = None;
    for _ in 0..80 {
        let mut at_work: Vec<(String, i64)> = p
            .at_work()
            .into_iter()
            .map(|id| (id.clone(), iter_of(&p, &id)))
            .collect();
        if at_work.is_empty() {
            broken = forgotten(&p, &edges, n).map(|edge| format!("quiet, but {edge}"));
            break;
        }
        let (id, _) = at_work.remove(dice.roll(at_work.len()));
        let verdict = ["GO", "FAIL", "PASS"][dice.roll(3)];
        let log = p.done(&id, verdict);
        trace.push(format!("{id} {verdict} -> {log:?}"));
        broken = log
            .iter()
            .filter(|l| l.len() == 2)
            .find_map(|s| not_waited_for(&p.pipeline, s, &edges, n, (&at_work, &log, &started)));
        started.extend(log);
        if broken.is_some() || p.over() {
            break;
        }
        assert!(
            trace.len() < 80,
            "a Run that never ends: {edges:?}, {trace:?}"
        );
    }
    broken.map(|why| format!("{why}: {edges:?} max {max_iter}, {trace:?}"))
}

#[test]
fn no_random_loop_starts_a_node_early_nor_goes_quiet_with_one_to_start() {
    let count = std::env::var("LAP_SEEDS").map_or(1_500, |n| n.parse().unwrap());
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(4)) as u64;
    let broken: Vec<(u64, String)> = std::thread::scope(|scope| {
        let shards: Vec<_> = (0..workers)
            .map(|w| {
                scope.spawn(move || {
                    (1..=count)
                        .skip(w as usize)
                        .step_by(workers as usize)
                        .filter_map(|seed| broken_rule(seed).map(|why| (seed, why)))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        shards.into_iter().flat_map(|s| s.join().unwrap()).collect()
    });
    assert!(
        broken.is_empty(),
        "{} of {count}, first ones:\n{}",
        broken.len(),
        broken
            .iter()
            .take(4)
            .map(|(s, w)| format!("{s}: {w}\n\n"))
            .collect::<String>()
    );
}
