//! The rule of the lap in progress, over random loops and random orders of
//! completion: no node starts before a feeder of its lap, and no Run goes quiet
//! while a node still has to start. Some inputs are required: their node starts
//! no lap without them, and is skipped at none they arrive at. Deterministic: the
//! seed is the case.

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
/// edge of that lap left the loop or closed it. Not one skipped at that lap for
/// want of a `required` input ([`wrongly_skipped`]).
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
    // A closer that a cycle inside the lap let run before the entry: the loop then
    // asked for a lap the entry, at work, could not start.
    let ran_ahead = p.run.loop_states["l"].current_iter > lap;
    let missing = edges.iter().find(|e| {
        let (from, to) = (e.0, e.1);
        if member(to) && to != "a" {
            let behind = member(from) && iter_of(p, to) < iter_of(p, from);
            let can_run = iter_of(p, to) == 0 || graph_resolver::reaches(&p.pipeline, to, from);
            fired(e) && behind && can_run
        } else {
            to == "z" && decided && !ran_ahead && fired(e) && !p.run.nodes.contains_key("z")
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

/// What a lap of a node delivered: its verdict, by node and lap.
type Delivered = std::collections::HashMap<(String, i64), String>;

/// Did the required input `from -> to` deliver for `lap` of its target? From a
/// member of its loop, at that lap; into a node after it, at the last one run.
fn arrived(delivered: &Delivered, edge: &Edge, n: usize, lap: i64) -> bool {
    let (from, to, when) = *edge;
    let member = |id: &str| MEMBERS[..n].contains(&id);
    let fires = |verdict: &String| when.is_empty() || verdict == when;
    if member(from) && member(to) {
        let at = delivered.get(&(from.to_string(), lap));
        return at.is_some_and(fires);
    }
    let laps = delivered.iter().filter(|((id, _), _)| id == from);
    laps.max_by_key(|((_, lap), _)| *lap)
        .is_some_and(|(_, verdict)| fires(verdict))
}

/// `start` (`c2`), or `skip`, against the `required` inputs of its node: a start
/// without one of them, or a skip of a node none of whose inputs is closed.
fn against_required(
    what: &str,
    is_skip: bool,
    required: &[Edge],
    edges: &[Edge],
    n: usize,
    delivered: &Delivered,
) -> Option<String> {
    let (who, lap) = what.split_at(1);
    let lap: i64 = lap.parse().unwrap();
    let missing = required
        .iter()
        .find(|e| e.1 == who && !arrived(delivered, e, n, lap));
    if !is_skip {
        return missing.map(|e| format!("{what} started without {e:?}"));
    }
    // Its required input waits for it in turn, inside the lap: one of the two gives
    // way, and the input may then come after all.
    let member = |id: &str| MEMBERS[..n].contains(&id);
    let mutual = |e: &&Edge| e.1 == who && member(who) && leads_to(edges, who, e.0);
    if required.iter().any(|e| mutual(&e)) {
        return None;
    }
    let mut fed = edges.iter().filter(|e| e.1 == who);
    (missing.is_none() && fed.any(|e| arrived(delivered, e, n, lap)))
        .then(|| format!("{what} skipped, though its inputs arrived"))
}

/// Some forward inputs of the loop, and of what follows it, to require.
fn random_required(dice: &mut Dice, edges: &[Edge]) -> Vec<Edge> {
    edges
        .iter()
        .filter(|(from, to, _)| *from != "start" && *to != "end" && *to != "a" && from < to)
        .filter(|(from, to, _)| (*from, *to) != ("y", "end"))
        .filter(|_| dice.roll(3) == 0)
        .copied()
        .collect()
}

/// Plays the loop of `seed` to its end; what went wrong, if anything did.
fn broken_rule(seed: u64, with_required: bool) -> Option<String> {
    let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    dice.roll(2);
    let (edges, n) = random_loop(&mut dice);
    let max_iter = 2 + dice.roll(2) as i64;
    let required = if with_required {
        random_required(&mut dice, &edges)
    } else {
        Vec::new()
    };
    let into: Vec<String> = edges
        .iter()
        .map(|e| match required.contains(e) {
            true => format!("{}.{}!", e.1, e.0),
            false => e.1.to_string(),
        })
        .collect();
    let ported = edges.iter().zip(&into);
    let ported: Vec<(&str, &str, &str)> = ported.map(|(e, to)| (e.0, to.as_str(), e.2)).collect();
    let mut p = play(&ported, &MEMBERS[..n], max_iter, &[]);
    let mut delivered = Delivered::new();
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
        let (id, lap) = at_work.remove(dice.roll(at_work.len()));
        let verdict = ["GO", "FAIL", "PASS"][dice.roll(3)];
        let skipped = p.skipped.len();
        delivered.insert((id.clone(), lap), verdict.to_string());
        let log = p.done(&id, verdict);
        // A cycle inside the lap is a loop of its own: once it goes round, its
        // members count its laps, which the lap in progress says nothing of.
        if p.run.loop_states.len() > 1 {
            return None;
        }
        let skips = &p.skipped[skipped..];
        trace.push(format!("{id} {verdict} -> {log:?}, skipped {skips:?}"));
        broken = log.iter().filter(|l| l.len() == 2).find_map(|s| {
            not_waited_for(&p.pipeline, s, &edges, n, (&at_work, &log, &started))
                .or_else(|| against_required(s, false, &required, &edges, n, &delivered))
        });
        started.extend(log);
        if broken.is_some() || p.over() {
            break;
        }
        assert!(
            trace.len() < 80,
            "a Run that never ends: {edges:?}, {trace:?}"
        );
    }
    // Judged at the end: an input may still arrive after a skip made too early.
    let wrongly_skipped = || {
        p.skipped
            .iter()
            .find_map(|s| against_required(s, true, &required, &edges, n, &delivered))
    };
    broken
        .or_else(wrongly_skipped)
        .map(|why| format!("{why}: {edges:?} required {required:?} max {max_iter}, {trace:?}"))
}

#[test]
fn no_random_loop_starts_a_node_early_nor_goes_quiet_with_one_to_start() {
    no_broken_rule(false);
}

#[test]
fn no_random_loop_starts_a_node_without_a_required_input_nor_skips_one_that_has_them() {
    no_broken_rule(true);
}

fn no_broken_rule(with_required: bool) {
    let count = std::env::var("LAP_SEEDS").map_or(1_500, |n| n.parse().unwrap());
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(4)) as u64;
    let broken: Vec<(u64, String)> = std::thread::scope(|scope| {
        let shards: Vec<_> = (0..workers)
            .map(|w| {
                scope.spawn(move || {
                    (1..=count)
                        .skip(w as usize)
                        .step_by(workers as usize)
                        .filter_map(|seed| broken_rule(seed, with_required).map(|why| (seed, why)))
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
