//! Which lap a Retry replays (CORE-644): one answer for the Retry and for its
//! preview, asked before anything is touched.
//!
//! In a collection it is the item asked for, else the node's current one. Any
//! other node replays from its current lap: naming another one is refused,
//! rather than ignored.

use pdo_pipeline::domain::pipeline::PipelineDef;

use crate::domain::lap_reset::retried_lap;
use crate::domain::loop_region::{bounded_region_for_member, collection_region_for_member};
use crate::domain::scheduler::is_in_a_loop_body;
use crate::domain::state::RunState;

/// The lap a Retry replays, and the one it starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryTarget {
    /// The lap the node is on, or the item of its collection to replay.
    pub lap: i64,
    /// The lap started: the same one in a loop, whose laps are counted by the
    /// loop, the next one anywhere else.
    pub start: i64,
}

impl RetryTarget {
    /// The target of the Retry of `node_id`, `iter` when the caller names one,
    /// or why there is none.
    pub fn resolve(
        pipeline: &PipelineDef,
        run_state: &RunState,
        node_id: &str,
        iter: Option<i64>,
    ) -> Result<Self, String> {
        if bounded_region_for_member(pipeline, node_id).is_some() {
            let lap = current_lap(pipeline, run_state, node_id, iter)?;
            return Ok(Self { lap, start: lap });
        }
        if let Some(region) = collection_region_for_member(pipeline, node_id) {
            let total = run_state
                .collection_states
                .get(&region.id)
                .map_or(0, |collection| collection.total_items);
            let item = item_of(run_state, node_id, iter, total)?;
            return Ok(Self {
                lap: item,
                start: item,
            });
        }
        let lap = current_lap(pipeline, run_state, node_id, iter)?;
        // Skipped in the body of a legacy `loop` node, it replays that lap: the
        // loop it enters counts from it.
        let replays = run_state.delivers_nothing(node_id) && is_in_a_loop_body(pipeline, node_id);
        let start = if replays { lap } else { lap + 1 };
        Ok(Self { lap, start })
    }
}

/// The item to replay in a collection of `total` items.
fn item_of(
    run_state: &RunState,
    node_id: &str,
    iter: Option<i64>,
    total: i64,
) -> Result<i64, String> {
    if total == 0 {
        return Err(format!(
            "node '{node_id}' runs once per item of a list, and it has no item to run again"
        ));
    }
    let current = || run_state.nodes.get(node_id).map(|node| node.iter);
    let item = iter.or_else(current).unwrap_or(total);
    if (1..=total).contains(&item) {
        return Ok(item);
    }
    let items = match total {
        1 => "its only item is 1".to_string(),
        _ => format!("its items are 1 to {total}"),
    };
    Err(format!("node '{node_id}' has no item {item}: {items}"))
}

/// The lap the node is on; `iter` may only name that one.
fn current_lap(
    pipeline: &PipelineDef,
    run_state: &RunState,
    node_id: &str,
    iter: Option<i64>,
) -> Result<i64, String> {
    let lap = retried_lap(pipeline, run_state, node_id);
    match iter {
        Some(asked) if asked != lap => Err(format!(
            "node '{node_id}' is at iteration {lap}: a Retry cannot replay iteration {asked}"
        )),
        _ => Ok(lap),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::event::{Event, EventKind};
    use crate::domain::projection::project;
    use serde_json::json;

    /// `gen`, the bounded loop `build`, `check`, then the fan-out of `item`.
    const PIPELINE: &str = r#"
name: target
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

    /// The Run whose collection has `items`, and where each of `started`, a node
    /// and its lap, runs.
    fn run(items: Option<i64>, started: &[(&str, i64)]) -> RunState {
        let event = |kind, node: Option<&str>, iter, payload| Event {
            id: None,
            run_id: "r".into(),
            ts: "t0".into(),
            kind,
            node_id: node.map(String::from),
            iter,
            payload: Some(payload),
        };
        let mut log = vec![event(
            EventKind::RunStarted,
            None,
            None,
            json!({ "pipeline_name": "target" }),
        )];
        log.extend(items.map(|total| match total {
            0 => event(
                EventKind::CollectionEmpty,
                None,
                None,
                json!({ "region_id": "fan" }),
            ),
            _ => event(
                EventKind::CollectionStarted,
                None,
                None,
                json!({ "region_id": "fan", "entry": "item", "total_items": total }),
            ),
        }));
        log.extend(
            started.iter().map(|(node, iter)| {
                event(EventKind::NodeStarted, Some(node), Some(*iter), json!({}))
            }),
        );
        project(&log).unwrap()
    }

    fn resolve(run: &RunState, node: &str, iter: Option<i64>) -> Result<(i64, i64), String> {
        let pipeline = pdo_pipeline::domain::pipeline::parse_pipeline(PIPELINE)
            .unwrap()
            .pipeline;
        RetryTarget::resolve(&pipeline, run, node, iter).map(|target| (target.lap, target.start))
    }

    #[test]
    fn an_item_of_a_collection_is_replayed_as_itself() {
        let fanned = run(Some(3), &[("item", 1), ("item", 2)]);
        assert_eq!(resolve(&fanned, "item", Some(1)), Ok((1, 1)));
        assert_eq!(resolve(&fanned, "item", Some(3)), Ok((3, 3)));
        assert_eq!(
            resolve(&fanned, "item", None),
            Ok((2, 2)),
            "its current one"
        );
        let reset = run(Some(3), &[]);
        assert_eq!(resolve(&reset, "item", None), Ok((3, 3)), "the last one");
    }

    #[test]
    fn an_item_that_does_not_exist_is_refused_and_named() {
        let two = run(Some(2), &[("item", 1), ("item", 2)]);
        for item in [0, 3] {
            assert_eq!(
                resolve(&two, "item", Some(item)),
                Err(format!(
                    "node 'item' has no item {item}: its items are 1 to 2"
                ))
            );
        }
        let one = run(Some(1), &[("item", 1)]);
        assert_eq!(
            resolve(&one, "item", Some(2)),
            Err("node 'item' has no item 2: its only item is 1".into())
        );
    }

    #[test]
    fn a_collection_without_items_has_nothing_to_replay() {
        for items in [None, Some(0)] {
            for iter in [None, Some(1)] {
                let refused = resolve(&run(items, &[]), "item", iter).unwrap_err();
                assert!(refused.contains("no item to run again"), "{refused}");
            }
        }
    }

    #[test]
    fn outside_a_collection_only_the_current_lap_can_be_named() {
        let started = run(None, &[("gen", 1), ("gen", 2), ("build", 2)]);
        for iter in [None, Some(2)] {
            assert_eq!(resolve(&started, "gen", iter), Ok((2, 3)), "the next one");
            assert_eq!(resolve(&started, "build", iter), Ok((2, 2)), "its lap");
        }
        for node in ["gen", "build"] {
            assert_eq!(
                resolve(&started, node, Some(1)),
                Err(format!(
                    "node '{node}' is at iteration 2: a Retry cannot replay iteration 1"
                ))
            );
        }
        assert_eq!(resolve(&run(None, &[]), "gen", None), Ok((1, 2)));
    }
}
