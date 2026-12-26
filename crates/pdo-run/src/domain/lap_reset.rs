//! Which laps a Retry resets in the loop of the node it retries.
//!
//! In a collection, a lap is an item: the Retry of item `K` resets lap `K` of
//! the node and of the members after it, and no other item (CORE-644).
//!
//! In a bounded loop, a member's `iter` is its lap (CORE-643). The Retry of a member on lap `N` resets the
//! laps `N` and later, its own and those of the members after it: the laps
//! before keep their files and stay readable, so the first node of the loop
//! reads the review of the lap before again. A Retry placed before the loop
//! resets every lap: its new pass reads nothing of the pass before
//! ([`crate::domain::loop_relap`]).

use pdo_pipeline::domain::pipeline::PipelineDef;

use crate::domain::loop_region::{bounded_region_for_member, collection_region_for_member};
use crate::domain::scheduler::dispatcher::reset_member_lap;
use crate::domain::state::RunState;

/// The laps of one node a Retry resets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LapScope {
    /// This lap and the later ones: a bounded loop.
    From(i64),
    /// This lap alone: an item of a collection.
    Only(i64),
}

impl LapScope {
    pub fn covers(self, lap: i64) -> bool {
        match self {
            Self::From(first) => lap >= first,
            Self::Only(item) => lap == item,
        }
    }
}

/// The laps a Retry resets in the loop of the node it retries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LapReset {
    pub scope: LapScope,
    /// The nodes it covers: the retried one, and the members of its loop reset
    /// with it. Any other node is reset whole.
    pub members: Vec<String>,
}

impl LapReset {
    /// The laps the Retry of `node_id`, on `lap`, resets in its loop, given the
    /// nodes invalidated after it. `None` outside a loop, and on lap 1 of a
    /// bounded one: every node is then reset whole.
    pub fn of(
        pipeline: &PipelineDef,
        node_id: &str,
        lap: i64,
        downstream: &[String],
    ) -> Option<Self> {
        let (region, scope) = match bounded_region_for_member(pipeline, node_id) {
            Some(_) if lap <= 1 => return None,
            Some(region) => (region, LapScope::From(lap)),
            None => (
                collection_region_for_member(pipeline, node_id)?,
                LapScope::Only(lap),
            ),
        };
        let mut members = vec![node_id.to_string()];
        members.extend(
            downstream
                .iter()
                .filter(|id| *id != node_id && region.members.contains(id))
                .cloned(),
        );
        Some(Self { scope, members })
    }

    /// The laps reset of `node_id`; `None` when it is reset whole.
    pub fn scope_of(&self, node_id: &str) -> Option<LapScope> {
        self.members
            .iter()
            .any(|member| member == node_id)
            .then_some(self.scope)
    }
}

/// The lap `node_id` is on when a Retry comes: its own, else, for a member of a
/// loop reset and not started again yet, the loop's.
pub fn retried_lap(pipeline: &PipelineDef, run_state: &RunState, node_id: &str) -> i64 {
    run_state
        .nodes
        .get(node_id)
        .map(|node| node.iter)
        .or_else(|| reset_member_lap(pipeline, run_state, node_id))
        .unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `gen`, the bounded loop `build`, `check`, then the fan-out of `item`,
    /// `polish`.
    const PIPELINE: &str = r#"
name: laps
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: gen, name: gen, type: script, outputs: [{ name: spec }] }
  - { id: build, name: build, type: script, outputs: [{ name: code }] }
  - { id: check, name: check, type: script, outputs: [{ name: review }] }
  - { id: item, name: item, type: script, outputs: [{ name: note }] }
  - { id: polish, name: polish, type: script, outputs: [{ name: text }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: gen, port: task } }
  - { source: { node: gen, port: spec }, target: { node: build, port: spec } }
  - { source: { node: build, port: code }, target: { node: check, port: code } }
  - source: { node: check, port: review }
    target: { node: build, port: review }
    when: { verdict: { eq: FAIL } }
  - source: { node: check, port: review }
    target: { node: item, port: review }
    when: { verdict: { eq: PASS } }
  - { source: { node: item, port: note }, target: { node: polish, port: note } }
  - { source: { node: polish, port: text }, target: { node: end, port: result } }
loops:
  - { id: lap, kind: bounded, members: [build, check], max_iter: 3 }
  - { id: fan, kind: collection, over: topics, members: [item, polish] }
"#;

    fn reset(node_id: &str, lap: i64, downstream: &[&str]) -> Option<LapReset> {
        let pipeline = pdo_pipeline::domain::pipeline::parse_pipeline(PIPELINE)
            .unwrap()
            .pipeline;
        let downstream: Vec<String> = downstream.iter().map(|id| id.to_string()).collect();
        LapReset::of(&pipeline, node_id, lap, &downstream)
    }

    #[test]
    fn a_member_on_lap_2_resets_its_loop_from_lap_2() {
        let lap = reset("build", 2, &["check", "end", "item"]).unwrap();
        assert_eq!(lap.scope_of("build"), Some(LapScope::From(2)));
        assert_eq!(lap.scope_of("check"), Some(LapScope::From(2)));
        assert_eq!(lap.scope_of("item"), None, "after the loop: reset whole");
        assert_eq!(lap.scope_of("end"), None);
    }

    #[test]
    fn lap_1_of_a_bounded_loop_and_a_node_outside_any_loop_reset_everything() {
        assert_eq!(reset("build", 1, &["check", "end", "item"]), None);
        assert_eq!(reset("gen", 2, &["build", "check", "end", "item"]), None);
    }

    #[test]
    fn an_item_resets_its_own_lap_of_the_members_from_the_retried_one_on() {
        for item in [1, 2] {
            let lap = reset("item", item, &["end", "polish"]).unwrap();
            assert_eq!(lap.scope_of("item"), Some(LapScope::Only(item)));
            assert_eq!(lap.scope_of("polish"), Some(LapScope::Only(item)));
            assert_eq!(lap.scope_of("end"), None, "after the collection: whole");
        }
        let lap = reset("polish", 1, &["end"]).unwrap();
        assert_eq!(lap.scope_of("item"), None, "before the retried node");
        assert_eq!(lap.scope_of("polish"), Some(LapScope::Only(1)));
    }

    #[test]
    fn a_scope_covers_the_laps_it_resets() {
        let covered = |scope: LapScope| (1..=3).filter(|lap| scope.covers(*lap)).collect();
        let from: Vec<i64> = covered(LapScope::From(2));
        let only: Vec<i64> = covered(LapScope::Only(2));
        assert_eq!((from, only), (vec![2, 3], vec![2]));
    }
}
