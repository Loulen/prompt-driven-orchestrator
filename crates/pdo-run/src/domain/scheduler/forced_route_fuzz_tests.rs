//! A route forced over random graphs, in random orders of completion: its target
//! starts, once, as soon as no branch at work leads to it and never before, and the
//! answer names nodes at work as long as it waits. Deterministic: the seed is the case.

use super::lap_in_progress_fuzz_tests::Dice;
use super::lap_play_tests::{play, Play};
use super::order_fuzz_tests::{random_graph, Edge, NODES};
use super::*;

/// `target`, then the nodes yet to end that lead to it through such nodes.
fn before(p: &Play, edges: &[Edge], target: &str) -> Vec<String> {
    let mut before = vec![target.to_string()];
    let mut next = 0;
    while next < before.len() {
        let into = |e: &&Edge| e.1.split('.').next() == Some(before[next].as_str());
        let fresh: Vec<String> = edges
            .iter()
            .filter(into)
            .map(|e| e.0.to_string())
            .filter(|from| !before.contains(from) && from != "start")
            .filter(|from| {
                let node = p.run.nodes.get(from);
                node.is_none_or(|n| !n.status.is_settled_complete())
            })
            .collect();
        before.extend(fresh);
        next += 1;
    }
    before
}

/// The nodes at work that lead to `target`.
fn leading_to(p: &Play, edges: &[Edge], target: &str) -> Vec<String> {
    let at_work = p.at_work();
    let mut leading = before(p, edges, target);
    leading.retain(|id| id != target && at_work.contains(id));
    leading
}

fn awaited(p: &Play, from: &str) -> Vec<String> {
    awaited_by_a_route(&p.pipeline, &p.run, from, &p.fields, &p.vars)
}

/// What the route forced in the Run of `seed` broke, if anything.
fn broken_rule(seed: u64) -> Option<String> {
    let mut dice = Dice::of(seed);
    let edges = random_graph(&mut dice);
    let verdicts = NODES.map(|_| ["GO", "NO"][dice.roll(2)]);
    let ported: Vec<_> = edges.iter().map(|e| (e.0, e.1.as_str(), e.2)).collect();
    let mut p = play(&ported, &[], 1, &[]);
    let nth = |id: &str| NODES.iter().position(|n| *n == id).unwrap();
    let mut trace: Vec<String> = Vec::new();
    let mut route: Option<(String, String)> = None;
    let fail = |why: &str, trace: &[String]| Some(format!("{seed}: {why}: {edges:?}, {trace:?}"));
    loop {
        let at_work = p.at_work();
        let Some((from, target)) = route.clone() else {
            // Forced from the last node to end, once the Run went some way.
            if at_work.is_empty() {
                return None;
            }
            let id = at_work[dice.roll(at_work.len())].clone();
            trace.push(format!("{id} -> {:?}", p.done(&id, verdicts[nth(&id)])));
            let ended = p.log.iter().any(|l| l == "END");
            let later = NODES[nth(&id) + 1..].iter().chain(&["end"]);
            let open: Vec<&&str> = later
                .filter(|t| p.run.nodes.get(**t).is_none_or(|n| n.pruned))
                .filter(|t| p.pipeline.nodes.iter().any(|n| n.id == **t))
                .collect();
            if ended || open.is_empty() {
                return None;
            }
            if dice.roll(2) == 0 {
                let target = open[dice.roll(open.len())].to_string();
                let log = p.force(&id, &target);
                trace.push(format!("{id} forced to {target} -> {log:?}"));
                route = Some((id, target));
            }
            continue;
        };
        let start = if target == "end" {
            "END".to_string()
        } else {
            format!("{target}1")
        };
        let holding = leading_to(&p, &edges, &target);
        let started = p.log.contains(&start);
        let named = awaited(&p, &from);
        if started && !holding.is_empty() {
            return fail(&format!("{start} did not wait for {holding:?}"), &trace);
        }
        if started {
            return None;
        }
        // Another branch reached `End`, which the target no longer leads to: the Run
        // ends without it, as without any node beside the way.
        let ended = p.log.iter().any(|l| l == "END");
        if ended && !before(&p, &edges, "end").contains(&target) {
            return None;
        }
        if p.over() || at_work.is_empty() {
            return fail(&format!("{start} never came, {:?}", p.log), &trace);
        }
        if named.is_empty() || !named.iter().all(|id| holding.contains(id)) {
            return fail(&format!("{named:?} named, {holding:?} at work"), &trace);
        }
        let id = at_work[dice.roll(at_work.len())].clone();
        trace.push(format!("{id} -> {:?}", p.done(&id, verdicts[nth(&id)])));
    }
}

#[test]
fn a_route_forced_over_a_random_graph_waits_for_what_leads_to_its_target_alone() {
    let count = std::env::var("ROUTE_SEEDS").map_or(400, |n| n.parse().unwrap());
    let broken: Vec<String> = (1..=count).filter_map(broken_rule).collect();
    let first = broken.iter().take(4).cloned().collect::<Vec<_>>();
    assert!(
        broken.is_empty(),
        "{} of {count}, first ones:\n{}",
        broken.len(),
        first.join("\n\n")
    );
}
