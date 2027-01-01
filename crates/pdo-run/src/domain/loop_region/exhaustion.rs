//! Where an exhausted bounded region leaves to: the exit edges that fire at its
//! last lap, with the `reason:` of the ones into `End`, and its « limit reached »
//! edge when it asked for a lap it does not have.

use super::RegionRuntime;
use pdo_pipeline::domain::pipeline::{limit_edge_of, EdgeDef, LoopRegion, PipelineDef};

/// A fired edge that leaves an exhausted region: `source` is the member it
/// starts from, `reason` the `reason:` an edge into `End` halts the Run on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionExit {
    pub source: String,
    pub target: String,
    pub reason: Option<String>,
    /// The « limit reached » edge: it brings the output that asked for a lap.
    pub limit: bool,
}

/// The outcome of an exhausted bounded region (ADR-0011 / #148).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExhaustionOutcome {
    /// An `iter >= max` (or otherwise matching) exit edge routes the exhaustion
    /// to one or more external targets: one exit per target, in edge order, the
    /// first that carries a `reason:` when several reach the same one.
    Routed(Vec<RegionExit>),
    /// No exit edge matched: the region is blocked "exhausted — unrouted"
    /// (routable by the Pipeline Manager), never a silent stall.
    Unrouted,
}

/// The edges of `member` that fire when its region is exhausted, judged on the
/// `frontmatter` of the member that closed the last lap, and the « limit reached »
/// edge out of it when `runtime` ran out of laps.
pub fn leaves_exhausted<'a>(
    pipeline: &'a PipelineDef,
    region: &LoopRegion,
    member: &str,
    runtime: &RegionRuntime,
    frontmatter: &std::collections::HashMap<String, serde_yaml::Value>,
    vars: &std::collections::HashMap<String, serde_yaml::Value>,
) -> Vec<&'a EdgeDef> {
    let edges = pipeline.edges.iter();
    let outgoing: Vec<&EdgeDef> = edges.filter(|e| e.source.node == member).collect();
    let iter = runtime.current_iter;
    let mut fired = crate::domain::edge_router::fired_edges(&outgoing, frontmatter, vars, iter);
    let limit = limit_edge_of(pipeline, region).filter(|e| e.source.node == member);
    fired.extend(limit.filter(|_| runtime.exhausted));
    fired
}

/// Decides what happens when a bounded region reaches `max_iter` with re-entry
/// still requested. Evaluates each member's outgoing edges at `iter = max_iter`
/// (reusing the conditional-edge router, so an `iter >= max` guard fires) and
/// collects the edges leaving the region (member → non-member). If any fire, the
/// exhaustion is `Routed` through them; otherwise it is `Unrouted`.
pub fn exhaustion_outcome(
    pipeline: &PipelineDef,
    region: &LoopRegion,
    runtime: &RegionRuntime,
    frontmatter: &std::collections::HashMap<String, serde_yaml::Value>,
    vars: &std::collections::HashMap<String, serde_yaml::Value>,
) -> ExhaustionOutcome {
    let member_set: std::collections::HashSet<&str> =
        region.members.iter().map(String::as_str).collect();

    let mut exits: Vec<RegionExit> = Vec::new();

    for member in &region.members {
        for e in leaves_exhausted(pipeline, region, member, runtime, frontmatter, vars) {
            if member_set.contains(e.target.node.as_str()) {
                continue;
            }
            let exit = RegionExit {
                source: member.clone(),
                target: e.target.node.clone(),
                reason: e.reason.clone(),
                limit: e.limit,
            };
            match exits.iter_mut().find(|x| x.target == exit.target) {
                None => exits.push(exit),
                Some(kept) if kept.reason.is_none() && exit.reason.is_some() => *kept = exit,
                Some(_) => {}
            }
        }
    }

    if exits.is_empty() {
        ExhaustionOutcome::Unrouted
    } else {
        ExhaustionOutcome::Routed(exits)
    }
}
