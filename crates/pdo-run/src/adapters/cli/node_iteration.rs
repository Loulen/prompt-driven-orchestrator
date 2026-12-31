//! The iteration a gesture of `pdo node` targets when `--iter` names none.

use anyhow::Result;
use pdo_platform::adapters::cli::daemon::{segment, Daemon};
use serde_json::Value;

/// The iteration a gesture targets: the one given, else the node's latest,
/// the one the node panel shows first (`1` for a node not started yet).
pub(super) fn iteration(
    daemon: &Daemon,
    run_id: &str,
    node_id: &str,
    given: Option<i64>,
) -> Result<i64> {
    match given {
        Some(iter) => Ok(iter),
        None => Ok(current(&run(daemon, run_id)?, node_id)),
    }
}

/// The iteration a recovery targets: the one given, else the interrupted one.
pub(super) fn interrupted_iteration(
    daemon: &Daemon,
    run_id: &str,
    node_id: &str,
    given: Option<i64>,
) -> Result<i64> {
    match given {
        Some(iter) => Ok(iter),
        None => Ok(interrupted(&run(daemon, run_id)?, node_id)),
    }
}

fn run(daemon: &Daemon, run_id: &str) -> Result<Value> {
    daemon
        .get(&format!("/runs/{}", segment(run_id)))?
        .ok()?
        .json()
}

fn current(run: &Value, node_id: &str) -> i64 {
    run["nodes"][node_id]["iter"].as_i64().unwrap_or(1)
}

/// The iteration of `node_id` to recover, as the node panel's Reopen picks it.
/// The items of a collection work side by side and their node speaks for one of
/// them: it is that one when it is interrupted, else the first that is. Any
/// other node has one iteration at a time, its current one.
fn interrupted(run: &Value, node_id: &str) -> i64 {
    let current = current(run, node_id);
    if !runs_per_item(run, node_id) {
        return current;
    }
    let node = &run["nodes"][node_id];
    let laps = || node["iterations"].as_array().into_iter().flatten();
    // An item whose launch failed has no lap of its own: its node says it.
    let shown = laps().find(|lap| lap["iter"] == current).unwrap_or(node);
    if shown["status"] == "interrupted" {
        return current;
    }
    let dead = laps().find(|lap| lap["status"] == "interrupted");
    dead.and_then(|lap| lap["iter"].as_i64()).unwrap_or(current)
}

fn runs_per_item(run: &Value, node_id: &str) -> bool {
    let governs = |region: &Value| {
        let mut members = region["members"].as_array().into_iter().flatten();
        region["entry"] == node_id || members.any(|member| member == node_id)
    };
    let regions = run["collection_states"].as_object();
    regions.is_some_and(|regions| regions.values().any(governs))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A node at lap `iter`, reading `status`, whose laps read `laps`.
    fn node(iter: i64, status: &str, laps: &[&str]) -> Value {
        let rows = (1..).zip(laps);
        let rows: Vec<Value> = rows
            .map(|(iter, status)| json!({ "iter": iter, "status": status }))
            .collect();
        json!({ "iter": iter, "status": status, "iterations": rows })
    }

    fn collection(item: Value) -> Value {
        let region = json!({ "entry": "item", "members": ["item"], "total_items": 3 });
        json!({ "nodes": { "item": item }, "collection_states": { "fan": region } })
    }

    #[test]
    fn the_item_to_recover_is_the_interrupted_one() {
        let (dead, works) = ("interrupted", "running");
        let cases = [
            (
                "dead behind another",
                node(3, dead, &[works, dead, works]),
                2,
            ),
            (
                "another one asks",
                node(1, "awaiting_user", &["awaiting_user", works, dead]),
                3,
            ),
            ("two are dead", node(3, dead, &[dead, dead, works]), 1),
            (
                "the node speaks for a dead one",
                node(3, dead, &[dead, works, dead]),
                3,
            ),
            (
                "its launch failed, no row",
                node(3, dead, &[dead, works]),
                3,
            ),
            ("none is dead", node(2, works, &["completed", works]), 2),
        ];
        for (name, item, expected) in cases {
            assert_eq!(interrupted(&collection(item), "item"), expected, "{name}");
        }
    }

    /// Lap 1 died and a Retry opened lap 2: lap 1 is over.
    #[test]
    fn any_other_node_is_recovered_at_its_current_lap() {
        let retried = node(2, "running", &["interrupted", "running"]);
        let run = json!({ "nodes": { "work": retried }, "collection_states": {} });
        assert_eq!(interrupted(&run, "work"), 2);
        assert_eq!(interrupted(&json!({ "nodes": {} }), "work"), 1);
    }
}
