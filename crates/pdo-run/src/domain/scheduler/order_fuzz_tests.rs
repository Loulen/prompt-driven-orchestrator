//! Random graphs without a loop, each played in several orders of completion:
//! no Run goes quiet, and whether it completes or waits for its user depends on the
//! verdicts alone, never on which branch ends last. Deterministic: the seed is the case.

use super::lap_in_progress_fuzz_tests::Dice;
use super::lap_play_tests::play;

pub(super) type Edge = (&'static str, String, &'static str);

pub(super) const NODES: [&str; 6] = ["a", "b", "c", "d", "e", "f"];

/// 3 to 6 nodes, each fed by one to three earlier ones or `start`, most edges
/// conditional, some inputs required; every node leads to `end`, or the
/// Run would end without waiting for it.
pub(super) fn random_graph(dice: &mut Dice) -> Vec<Edge> {
    let n = 3 + dice.roll(4);
    let mut edges: Vec<Edge> = Vec::new();
    for (t, id) in NODES.iter().enumerate().take(n) {
        let mut feeders: Vec<usize> = (0..1 + dice.roll(3)).map(|_| dice.roll(t + 1)).collect();
        feeders.sort_unstable();
        feeders.dedup();
        for from in feeders {
            if from == t {
                edges.push(("start", id.to_string(), ""));
                continue;
            }
            let required = dice.roll(5) == 0;
            let into = match required {
                true => format!("{id}.{}!", NODES[from]),
                false => id.to_string(),
            };
            edges.push((NODES[from], into, ["GO", "GO", ""][dice.roll(3)]));
        }
    }
    for id in &NODES[..n] {
        if dice.roll(4) == 0 || !edges.iter().any(|e| e.0 == *id) {
            edges.push((id, "end".into(), ["GO", ""][dice.roll(2)]));
        }
    }
    edges
}

/// How the Run lands, its nodes ending in the order `order` draws: `END`, a
/// `PARK:<code>`, or `quiet` with nothing at work and neither of them.
fn landing(edges: &[Edge], verdicts: &[&str], order: &mut Dice) -> String {
    let edges: Vec<(&str, &str, &str)> = edges.iter().map(|e| (e.0, e.1.as_str(), e.2)).collect();
    let mut p = play(&edges, &[], 1, &[]);
    let mut landed = "quiet".to_string();
    loop {
        let at_work = p.at_work();
        if at_work.is_empty() {
            return landed;
        }
        let id = &at_work[order.roll(at_work.len())];
        let nth = NODES.iter().position(|n| n == id).unwrap();
        let log = p.done(id, verdicts[nth]);
        let mut over = log.iter().filter(|l| *l == "END" || l.starts_with("PARK"));
        if let Some(over) = over.next() {
            landed.clone_from(over);
        }
    }
}

#[test]
fn no_random_graph_goes_quiet_nor_lands_elsewhere_for_the_order_its_branches_end_in() {
    let count = std::env::var("ORDER_SEEDS").map_or(300, |n| n.parse().unwrap());
    for seed in 1..=count {
        let mut dice = Dice::of(seed);
        let edges = random_graph(&mut dice);
        let verdicts: Vec<&str> = NODES.map(|_| ["GO", "NO"][dice.roll(2)]).to_vec();
        let first = landing(&edges, &verdicts, &mut dice);
        assert_ne!(first, "quiet", "seed {seed}: {edges:?} {verdicts:?}");
        for _ in 0..5 {
            let other = landing(&edges, &verdicts, &mut dice);
            assert_eq!(first, other, "seed {seed}: {edges:?} {verdicts:?}");
        }
    }
}
