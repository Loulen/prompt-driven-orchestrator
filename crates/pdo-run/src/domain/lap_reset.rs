//! From which lap a Retry resets the members of a bounded loop (CORE-643).
//!
//! A member's `iter` is its lap. The Retry of a member on lap `N` resets the
//! laps `N` and later, its own and those of the members after it: the laps
//! before keep their files and stay readable, so the first node of the loop
//! reads the review of the lap before again. A Retry placed before the loop
//! resets every lap: its new pass reads nothing of the pass before
//! ([`crate::domain::loop_relap`]).

use pdo_pipeline::domain::pipeline::PipelineDef;

use crate::domain::loop_region::bounded_region_for_member;
use crate::domain::scheduler::dispatcher::reset_member_lap;
use crate::domain::state::RunState;

/// The laps a Retry resets in the loop of the node it retries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LapReset {
    /// The lap of the retried node: this one and the later ones are reset.
    pub from_lap: i64,
    /// The nodes it covers: the retried one, and the members of its loop reset
    /// with it. Any other node is reset whole.
    pub members: Vec<String>,
}

impl LapReset {
    /// The laps the Retry of `node_id`, on `lap`, resets in its loop, given the
    /// nodes invalidated after it. `None` on lap 1 and outside a bounded loop:
    /// every node is then reset whole.
    pub fn of(
        pipeline: &PipelineDef,
        node_id: &str,
        lap: i64,
        downstream: &[String],
    ) -> Option<Self> {
        let region = bounded_region_for_member(pipeline, node_id)?;
        if lap <= 1 {
            return None;
        }
        let mut members = vec![node_id.to_string()];
        members.extend(
            downstream
                .iter()
                .filter(|id| *id != node_id && region.members.contains(id))
                .cloned(),
        );
        Some(Self {
            from_lap: lap,
            members,
        })
    }

    /// The first lap reset of `node_id`; `None` when it is reset whole.
    pub fn from_lap_of(&self, node_id: &str) -> Option<i64> {
        self.members
            .iter()
            .any(|member| member == node_id)
            .then_some(self.from_lap)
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

    /// `gen`, the bounded loop `build`, `check`, then the fan-out of `item`.
    const PIPELINE: &str = r#"
name: laps
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: gen, name: gen, type: script, outputs: [{ name: spec }] }
  - { id: build, name: build, type: script, outputs: [{ name: code }] }
  - { id: check, name: check, type: script, outputs: [{ name: review }] }
  - { id: item, name: item, type: script, outputs: [{ name: note }] }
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
  - { source: { node: item, port: note }, target: { node: end, port: result } }
loops:
  - { id: lap, kind: bounded, members: [build, check], max_iter: 3 }
  - { id: fan, kind: collection, over: topics, members: [item] }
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
        assert_eq!(lap.from_lap_of("build"), Some(2));
        assert_eq!(lap.from_lap_of("check"), Some(2));
        assert_eq!(lap.from_lap_of("item"), None, "after the loop: reset whole");
        assert_eq!(lap.from_lap_of("end"), None);
    }

    #[test]
    fn lap_1_and_a_node_outside_a_bounded_loop_reset_everything() {
        assert_eq!(reset("build", 1, &["check", "end", "item"]), None);
        assert_eq!(reset("gen", 2, &["build", "check", "end", "item"]), None);
        assert_eq!(reset("item", 2, &["end"]), None, "a lap of a collection");
    }
}
