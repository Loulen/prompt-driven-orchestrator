//! Was an edge taken at a lap (ADR draft-branches-prises-a-la-lecture)? Read on the
//! state the Run had when that lap ended, with the functions that route it: what is
//! displayed and what is played cannot diverge.

use super::*;
use crate::domain::loop_region::{
    bounded_region_for_member, bounded_region_reentered_by_edge, collection_region_for_member,
    leaves_exhausted, LapDecision,
};
use crate::domain::state::PARK_REGION_BUDGET_EXHAUSTED;
use pdo_pipeline::domain::pipeline::{limited_loop, EdgeDef, LoopRegion};

/// What the routing did with an edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taken {
    Yes {
        forced: bool,
    },
    No(Option<HeldBack>),
    /// Its source is still to end, or the loop still to leave.
    NotYet,
    /// A legacy `loop` or `switch` node, or the inside of a collection.
    Unknown,
}

/// Why an edge that fired led nowhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldBack {
    NoLapLeft,
    LoopClosed,
    CostCap,
}

/// What decided an edge: the node whose output was read, and the edge whose
/// condition read it.
pub struct Judged<'a> {
    pub taken: Taken,
    pub read: Option<(&'a str, &'a EdgeDef)>,
}

impl Judged<'_> {
    fn unread(taken: Taken) -> Self {
        Self { taken, read: None }
    }
}

/// The lap an edge is asked about: `None` when its source is in no bounded loop.
/// `is_open`: the source may still play it.
#[derive(Debug, Clone, Copy)]
pub struct AskedLap {
    pub lap: Option<i64>,
    pub is_last: bool,
    pub is_open: bool,
}

impl AskedLap {
    fn undecided(self) -> Taken {
        match self.is_open {
            true => Taken::NotYet,
            false => Taken::No(None),
        }
    }
}

/// What the routing did with `edge` at the lap `asked`, `run_state` being the state
/// of the Run when that lap ended.
pub fn branch_taken<'a>(
    pipeline: &'a PipelineDef,
    run_state: &'a RunState,
    edge: &'a EdgeDef,
    asked: AskedLap,
    frontmatter_by_node: &'a HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &'a HashMap<String, serde_yaml::Value>,
) -> Judged<'a> {
    Laps::new(pipeline, run_state, frontmatter_by_node, vars).judge(edge, asked)
}

/// The nodes the target of `edge`, just taken, waits for before it starts, in the
/// order of the pipeline. Empty once it started.
pub fn awaited_by_a_branch(
    pipeline: &PipelineDef,
    run_state: &RunState,
    edge: &EdgeDef,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<String> {
    let laps = Laps::new(pipeline, run_state, frontmatter_by_node, vars);
    let (source, target) = (edge.source.node.as_str(), edge.target.node.as_str());
    let on_demand = pipeline.nodes.iter().any(|n| n.id == target && n.on_demand);
    if on_demand || laps.has_followed(source, target) {
        return Vec::new();
    }
    let region = bounded_region_for_member(pipeline, source).map(|r| r.id.as_str());
    let route = |id: &&str| {
        run_state
            .forced_routes
            .get(*id)
            .is_some_and(|t| t == target)
    };
    if let Some(from) = [Some(source), region].into_iter().flatten().find(route) {
        return awaited_by_a_route(pipeline, run_state, from, frontmatter_by_node, vars);
    }
    let held = match collection_started_at(pipeline, source, target) {
        Some(region) if is_decided(laps, region, target) => Vec::new(),
        Some(region) => collection_held_by(laps, region, target, Some(source), &[]),
        None => held_by(laps, target, Some(source), &[]),
    };
    if held.is_empty() {
        return Vec::new();
    }
    nodes_that_hold(laps, held, target)
}

impl<'a> Laps<'a> {
    fn judge(self, edge: &'a EdgeDef, asked: AskedLap) -> Judged<'a> {
        let (pipeline, run_state) = (self.pipeline, self.run_state);
        let source = edge.source.node.as_str();
        let mut nodes = pipeline.nodes.iter();
        match nodes.find(|n| n.id == source).map(|n| &n.node_type) {
            Some(NodeType::Start) => return Judged::unread(self.launched(asked)),
            Some(NodeType::Loop | NodeType::Switch) => return Judged::unread(Taken::Unknown),
            _ => {}
        }
        if edge.limit {
            return self.judge_limit(edge, asked);
        }
        if let Some(region) = collection_region_for_member(pipeline, source) {
            return Judged::unread(self.judge_barrier(region, edge, asked));
        }
        let node = run_state.nodes.get(source);
        let Some(node) = node.filter(|n| asked.lap.is_none_or(|lap| n.iter >= lap)) else {
            return Judged::unread(match self.may_play(source, asked) {
                true => asked.undecided(),
                false => Taken::No(None),
            });
        };
        if !node.status.is_settled_complete() {
            return Judged::unread(asked.undecided());
        }
        if node.pruned {
            return Judged::unread(Taken::No(None));
        }
        self.judge_settled(edge, node.iter, asked)
    }

    /// `edge`, whose source ended `lap`.
    fn judge_settled(self, edge: &'a EdgeDef, lap: i64, asked: AskedLap) -> Judged<'a> {
        let (pipeline, run_state, vars) = (self.pipeline, self.run_state, self.vars);
        let (source, target) = (edge.source.node.as_str(), edge.target.node.as_str());
        let by_own = |taken| Judged {
            taken,
            read: Some((source, edge)),
        };
        let fired = edges_fired_by(pipeline, run_state, source, self.frontmatter_by_node, vars);
        let forced = run_state.forced_routes.contains_key(source);
        let back = bounded_region_reentered_by_edge(pipeline, source, target);
        if fired.iter().any(|e| std::ptr::eq(*e, edge)) {
            return by_own(match back.filter(|_| !forced) {
                Some(region) => self.next_lap(region, lap, asked),
                None => Taken::Yes { forced },
            });
        }
        let region = bounded_region_for_member(pipeline, source);
        let Some(region) = region.filter(|region| !is_member(region, target)) else {
            // A route forced out of the loop does not hide why no lap followed.
            let let_through = forced
                && let_through(self, source)
                    .iter()
                    .any(|e| std::ptr::eq(*e, edge));
            return by_own(match back.filter(|_| let_through) {
                Some(region) => match self.next_lap(region, lap, asked) {
                    Taken::No(why) => Taken::No(why),
                    _ => Taken::No(None),
                },
                None => Taken::No(None),
            });
        };
        match run_state.forced_routes.get(region.id.as_str()) {
            Some(to) if to == target => by_own(match takers(self, &region.id, target).is_empty() {
                true => asked.undecided(),
                false => Taken::Yes { forced: true },
            }),
            Some(_) => by_own(Taken::No(None)),
            None => match self.closes_through(region, edge) {
                Some(member) => Judged {
                    taken: Taken::Yes { forced: false },
                    read: Some((member, edge)),
                },
                None => by_own(Taken::No(None)),
            },
        }
    }

    fn launched(self, asked: AskedLap) -> Taken {
        let run_state = self.run_state;
        if run_state.status.before_first_node() {
            return Taken::NotYet;
        }
        match run_state.nodes.is_empty() && !asked.is_open {
            true => Taken::No(None),
            false => Taken::Yes { forced: false },
        }
    }

    /// Does the back-edge that fired at `lap` open the next one?
    fn next_lap(self, region: &LoopRegion, lap: i64, asked: AskedLap) -> Taken {
        let run_state = self.run_state;
        let over_budget = run_state.awaiting_reason_code.as_deref()
            == Some(PARK_REGION_BUDGET_EXHAUSTED)
            && run_state.awaiting_region_id.as_deref() == Some(region.id.as_str());
        // No decision: another member had opened that lap already.
        match decide_reentry(self, region, lap).map(|r| (r.ended, r.decision)) {
            Some((true, _)) => Taken::No(Some(HeldBack::LoopClosed)),
            Some((_, LapDecision::Exhausted)) => Taken::No(Some(HeldBack::NoLapLeft)),
            _ if asked.is_last && over_budget => Taken::No(Some(HeldBack::CostCap)),
            // The Run ended before that lap.
            _ if asked.is_last && !asked.is_open => Taken::No(None),
            _ => Taken::Yes { forced: false },
        }
    }

    /// The other member that closed the last lap of `region`, and whose output let
    /// `edge` through: how the loop leaves is read on that one.
    fn closes_through(self, region: &LoopRegion, edge: &EdgeDef) -> Option<&'a str> {
        let vars = vars_under_cap(self.run_state, region, self.vars);
        closing_members(self, region)
            .into_iter()
            .find_map(|(n, _)| {
                let closed = decide_reentry(self, region, n.iter)?;
                let fields = self.frontmatter_by_node.get(&n.node_id)?;
                let source = edge.source.node.as_str();
                let leaves = leaves_exhausted(
                    self.pipeline,
                    region,
                    source,
                    &closed.runtime(),
                    fields,
                    &vars,
                );
                (matches!(closed.decision, LapDecision::Exhausted)
                    && leaves.iter().any(|e| std::ptr::eq(*e, edge)))
                .then_some(n.node_id.as_str())
            })
    }

    /// The « limit reached » edge speaks for the loop: what is read is the output of
    /// the member that asked for one more lap.
    fn judge_limit(self, edge: &'a EdgeDef, asked: AskedLap) -> Judged<'a> {
        let (pipeline, run_state) = (self.pipeline, self.run_state);
        let Some(region) = limited_loop(pipeline, edge) else {
            return Judged::unread(Taken::No(None));
        };
        if !self.follows_the_limit(edge) {
            let is_dead = limit_edge_is_dead(self, edge, &mut HashSet::new());
            return Judged::unread(match is_dead {
                true => Taken::No(None),
                false => asked.undecided(),
            });
        }
        let members = self.asked_past_the_limit(region);
        let own = members.iter().find(|m| **m == edge.source.node);
        let read = own.or(members.first()).and_then(|member| {
            let (node, fields) = (
                run_state.nodes.get(*member)?,
                self.frontmatter_by_node.get(*member)?,
            );
            let lap = node.iter;
            let back =
                back_edge_fired_by(pipeline, run_state, region, member, lap, fields, self.vars)?;
            Some((*member, back))
        });
        Judged {
            taken: Taken::Yes { forced: false },
            read,
        }
    }

    /// The edges out of a collection fire together, once every item has ended,
    /// whatever their condition says ([`evaluate_collection_barrier`]).
    fn judge_barrier(self, region: &LoopRegion, edge: &EdgeDef, asked: AskedLap) -> Taken {
        let run_state = self.run_state;
        let source = edge.source.node.as_str();
        if is_member(region, &edge.target.node) {
            return Taken::Unknown;
        }
        let route = run_state.forced_routes.get(source);
        let states = &run_state.collection_states;
        let is_done = states.get(region.id.as_str()).is_some_and(|c| c.done);
        match (is_done, route) {
            _ if run_state.is_pruned(source) => Taken::No(None),
            (true, Some(to)) if *to != edge.target.node => Taken::No(None),
            (true, route) => Taken::Yes {
                forced: route.is_some(),
            },
            (false, _) if self.is_dead(source) => Taken::No(None),
            (false, _) => asked.undecided(),
        }
    }

    /// May `source`, which has not started the lap asked about, still play it?
    fn may_play(self, source: &str, asked: AskedLap) -> bool {
        if self.is_dead(source) {
            return false;
        }
        let region = bounded_region_for_member(self.pipeline, source);
        let Some((region, lap)) = region.zip(asked.lap) else {
            return true;
        };
        lap_never_started(self.run_state, region, lap)
            || self.still_to_come(region, lap, None).contains(source)
    }

    fn is_dead(self, id: &str) -> bool {
        let (fields, vars) = (self.frontmatter_by_node, self.vars);
        let mut seen = HashSet::new();
        is_node_dead(self.pipeline, self.run_state, id, fields, vars, &mut seen)
    }

    /// Did `target` start on what `source` just brought it? In their loop, the lap
    /// it ran before says nothing.
    fn has_followed(self, source: &str, target: &str) -> bool {
        let lap = |id: &str| self.run_state.nodes.get(id).map(|n| n.iter);
        let same_loop = shared_region(self.pipeline, source, target).is_some()
            && bounded_region_reentered_by_edge(self.pipeline, source, target).is_none();
        lap(target).is_some_and(|ran| !same_loop || lap(source).is_none_or(|lap| ran >= lap))
    }
}
