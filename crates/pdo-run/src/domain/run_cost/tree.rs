//! The **Coût de l'arbre** (ADR-0101): a Run's own cost, the
//! **Coût du Run parent** (ADR-0058, untouched), plus the own cost of every
//! descendant, summed **on read**. Never persisted.
//!
//! Pure over already-folded [`CostStat`]s: the caller folds each Run of the
//! tree independently (the memoized per-Run fold) and hands the results here
//! with their depth ([`RunTree::descendants`]).
//!
//! The ADR-0052/0058 honesty rule holds over the tree:
//! - a Run whose cost is **not computable** (`None`) refuses the sum of every
//!   slice it belongs to (the total, the children, its depth); the other
//!   slices stay readable;
//! - a Run with a harness that has **no cost source** makes those sums
//!   unavailable too (`uncosted_harnesses` non-empty, "—" with the reason),
//!   while the per-harness `by_harness` slices are still cumulated;
//! - a **lower bound** (`partial`) propagates: the sum is a lower bound.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use crate::domain::state::{CostStat, DepthCost, HarnessCost, TreeCost};

/// The tree of the log's Runs, from their `(run_id, parent_run_id)` links:
/// built once, walked from any Run. A Run whose parent is not among the links
/// (forgotten) roots its own tree, so a forgotten descendant takes its subtree
/// out of its ancestors'.
#[derive(Debug, Clone, Default)]
pub struct RunTree {
    children: HashMap<String, Vec<String>>,
}

impl RunTree {
    pub fn from_links<'a, I>(links: I) -> Self
    where
        I: IntoIterator<Item = (&'a str, Option<&'a str>)>,
    {
        let mut children: HashMap<String, Vec<String>> = HashMap::new();
        for (run_id, parent) in links {
            if let Some(parent) = parent {
                children
                    .entry(parent.to_string())
                    .or_default()
                    .push(run_id.to_string());
            }
        }
        for kids in children.values_mut() {
            kids.sort_unstable();
        }
        Self { children }
    }

    /// Every descendant of `root` with its depth (1 = direct child), breadth
    /// first. A cycle, which the daemon never writes, is cut rather than
    /// looped on.
    pub fn descendants(&self, root: &str) -> Vec<(String, u32)> {
        let mut seen: HashSet<&str> = HashSet::from([root]);
        let mut out = Vec::new();
        let mut queue: VecDeque<(&str, u32)> = VecDeque::from([(root, 0)]);
        while let Some((run_id, depth)) = queue.pop_front() {
            for kid in self
                .children
                .get(run_id)
                .map(Vec::as_slice)
                .unwrap_or_default()
            {
                if seen.insert(kid) {
                    out.push((kid.clone(), depth + 1));
                    queue.push_back((kid, depth + 1));
                }
            }
        }
        out
    }
}

/// Sum costs under the honesty rule: `None` when any member is `None`.
pub fn sum_costs<'a, I>(costs: I) -> Option<CostStat>
where
    I: IntoIterator<Item = &'a Option<CostStat>>,
{
    let mut usd = 0.0;
    let mut unpriced: BTreeSet<String> = BTreeSet::new();
    let mut uncosted: BTreeSet<String> = BTreeSet::new();
    let mut harnesses: BTreeMap<String, HarnessCost> = BTreeMap::new();
    for cost in costs {
        let cost = cost.as_ref()?;
        usd += cost.usd;
        unpriced.extend(cost.unpriced_models.iter().cloned());
        uncosted.extend(cost.uncosted_harnesses.iter().cloned());
        for slice in &cost.by_harness {
            harnesses
                .entry(slice.harness.clone())
                .and_modify(|acc| {
                    acc.usd += slice.usd;
                    acc.partial |= slice.partial;
                    acc.reported_in_usd &= slice.reported_in_usd;
                    acc.unpriced_models
                        .extend(slice.unpriced_models.iter().cloned());
                    acc.unpriced_models.sort();
                    acc.unpriced_models.dedup();
                })
                .or_insert_with(|| slice.clone());
        }
    }
    let by_harness: Vec<HarnessCost> = harnesses.into_values().collect();
    if !uncosted.is_empty() {
        // The shape of a single unavailable Run: no total, no lower bound, the
        // slices still say themselves.
        return Some(CostStat {
            usd: 0.0,
            partial: false,
            unpriced_models: Vec::new(),
            uncosted_harnesses: uncosted.into_iter().collect(),
            by_harness,
        });
    }
    let unpriced_models: Vec<String> = unpriced.into_iter().collect();
    Some(CostStat {
        usd,
        partial: !unpriced_models.is_empty(),
        unpriced_models,
        uncosted_harnesses: Vec::new(),
        by_harness,
    })
}

/// The Coût de l'arbre of a Run, from its own cost and each descendant's
/// `(depth, cost)`. `None` for a Run without descendant: its surfaces stay as
/// they were.
pub fn tree_cost(
    parent: Option<CostStat>,
    descendants: &[(u32, Option<CostStat>)],
) -> Option<TreeCost> {
    if descendants.is_empty() {
        return None;
    }
    let child_costs: Vec<Option<CostStat>> = descendants.iter().map(|(_, c)| c.clone()).collect();
    let children = sum_costs(&child_costs);
    let total = sum_costs(std::iter::once(&parent).chain(child_costs.iter()));

    let mut depths: BTreeMap<u32, Vec<Option<CostStat>>> = BTreeMap::new();
    for (depth, cost) in descendants {
        depths.entry(*depth).or_default().push(cost.clone());
    }
    let by_depth = depths
        .into_iter()
        .map(|(depth, costs)| DepthCost {
            depth,
            runs: costs.len() as u32,
            cost: sum_costs(&costs),
        })
        .collect();

    let unavailable_runs = std::iter::once(&parent)
        .chain(child_costs.iter())
        .filter(|c| c.is_none())
        .count() as u32;

    Some(TreeCost {
        total,
        parent,
        children,
        descendants: descendants.len() as u32,
        by_depth,
        unavailable_runs,
    })
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::domain::state::CostForm;

    /// A Run's cost from `claude 1 + pi 2 mystery + opencode ?`: what each harness cost, the model it
    /// has no price for, `?` for a harness that does not tell its cost. `-` is a cost nobody can read.
    fn cost(told: &str) -> Option<CostStat> {
        let mut cost = CostStat {
            usd: 0.0,
            partial: false,
            unpriced_models: Vec::new(),
            uncosted_harnesses: Vec::new(),
            by_harness: Vec::new(),
        };
        for told in told.split(" + ") {
            let words: Vec<&str> = told.split(' ').collect();
            let (harness, usd) = match words[..] {
                ["-"] => return None,
                [harness, "?"] => {
                    cost.uncosted_harnesses.push(harness.into());
                    continue;
                }
                [harness, usd, ..] => (harness, usd.parse().unwrap()),
                _ => panic!("{told}"),
            };
            let unpriced: Vec<String> = words[2..].iter().map(|model| model.to_string()).collect();
            cost.usd += usd;
            cost.partial |= !unpriced.is_empty();
            cost.unpriced_models.extend(unpriced.clone());
            cost.by_harness.push(HarnessCost {
                harness: harness.into(),
                usd,
                form: CostForm::Derived,
                partial: !unpriced.is_empty(),
                unpriced_models: unpriced,
                reported_in_usd: harness == "pi",
            });
        }
        Some(cost)
    }

    fn told(cost: &Option<CostStat>) -> String {
        let Some(cost) = cost else {
            return "-".into();
        };
        let amount = |usd: f64, partial: bool, unpriced: &[String]| {
            let usd = (usd * 1e6).round() / 1e6;
            let least = if partial { " at least" } else { "" };
            format!("{usd}{least} {}", unpriced.join(" "))
                .trim_end()
                .to_string()
        };
        let harnesses = cost.by_harness.iter().map(|harness| {
            let exact = if harness.reported_in_usd { "" } else { "~" };
            let amount = amount(harness.usd, harness.partial, &harness.unpriced_models);
            format!("{} {exact}{amount}", harness.harness)
        });
        let harnesses = harnesses.collect::<Vec<_>>().join(" + ");
        let total = amount(cost.usd, cost.partial, &cost.unpriced_models);
        match cost.uncosted_harnesses.join(" ") {
            silent if silent.is_empty() => format!("{total} = {harnesses}"),
            silent => format!("{total} without {silent} = {harnesses}"),
        }
    }

    fn tree(parent: &str, descendants: &[(u32, &str)]) -> Vec<String> {
        let descendants: Vec<_> = descendants
            .iter()
            .map(|(at, told)| (*at, cost(told)))
            .collect();
        let Some(tree) = tree_cost(cost(parent), &descendants) else {
            return Vec::new();
        };
        let mut out = vec![
            format!("total {}", told(&tree.total)),
            format!("parent {}", told(&tree.parent)),
            format!("{} below {}", tree.descendants, told(&tree.children)),
        ];
        for depth in &tree.by_depth {
            out.push(format!(
                "{} at {} {}",
                depth.runs,
                depth.depth,
                told(&depth.cost)
            ));
        }
        if tree.unavailable_runs > 0 {
            out.push(format!("{} unreadable", tree.unavailable_runs));
        }
        out
    }

    /// The cost of a Run and of all those it launched, depth by depth. A cost nobody can read takes
    /// away every sum it is in, and no other.
    #[test]
    fn what_a_run_and_its_children_cost() {
        assert_eq!(tree("claude 1", &[]), Vec::<String>::new());
        assert_eq!(
            tree(
                "claude 0.8",
                &[(2, "pi 1.3"), (1, "claude 1 + pi 2"), (1, "claude 1.1")]
            ),
            [
                "total 6.2 = claude ~2.9 + pi 3.3",
                "parent 0.8 = claude ~0.8",
                "3 below 5.4 = claude ~2.1 + pi 3.3",
                "2 at 1 4.1 = claude ~2.1 + pi 2",
                "1 at 2 1.3 = pi 1.3"
            ]
        );
        assert_eq!(
            tree("claude 1", &[(1, "pi 2"), (2, "-")]),
            [
                "total -",
                "parent 1 = claude ~1",
                "2 below -",
                "1 at 1 2 = pi 2",
                "1 at 2 -",
                "1 unreadable"
            ]
        );
        assert_eq!(
            tree("-", &[(1, "claude 2")]),
            [
                "total -",
                "parent -",
                "1 below 2 = claude ~2",
                "1 at 1 2 = claude ~2",
                "1 unreadable"
            ]
        );
        // A lower bound anywhere, a harness that tells nothing anywhere.
        assert_eq!(
            tree(
                "claude 1 opus-9",
                &[(1, "claude 2 mystery"), (1, "claude 2 mystery")]
            ),
            [
                "total 5 at least mystery opus-9 = claude ~5 at least mystery opus-9",
                "parent 1 at least opus-9 = claude ~1 at least opus-9",
                "2 below 4 at least mystery = claude ~4 at least mystery",
                "2 at 1 4 at least mystery = claude ~4 at least mystery"
            ]
        );
        assert_eq!(
            tree(
                "claude 1 mystery",
                &[
                    (1, "claude 2 + opencode ?"),
                    (2, "agy ?"),
                    (2, "opencode ?")
                ]
            ),
            [
                "total 0 without agy opencode = claude ~3 at least mystery",
                "parent 1 at least mystery = claude ~1 at least mystery",
                "3 below 0 without agy opencode = claude ~2",
                "1 at 1 0 without opencode = claude ~2",
                "2 at 2 0 without agy opencode = "
            ]
        );
    }

    /// Who a Run launched, from what each Run says of its parent.
    #[test]
    fn who_a_run_launched() {
        let below = |run: &str, links: &str| -> String {
            let links: Vec<_> = links
                .split_whitespace()
                .map(|link| match link.split_once('<') {
                    Some((run, parent)) => (run, Some(parent)),
                    None => (link, None),
                })
                .collect();
            let below = RunTree::from_links(links).descendants(run);
            let below = below.iter().map(|(run, depth)| format!("{run}@{depth}"));
            below.collect::<Vec<_>>().join(" ")
        };
        let runs = "root b<root a<root a1<a a1x<a1 other o1<other";
        assert_eq!(below("root", runs), "a@1 b@1 a1@2 a1x@3");
        assert_eq!(below("a", runs), "a1@1 a1x@2");
        assert_eq!(below("a1x", runs), "");
        // `a` was forgotten, and what it launched with it.
        assert_eq!(below("root", "root b<root a1<a"), "b@1");
        // The daemon never writes a circle: it is cut.
        assert_eq!(below("x", "x<y y<x"), "y@1");
    }
}
