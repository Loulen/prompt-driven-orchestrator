//! `pdo run branches`: the edges of a Run, lap by lap, as text.

use serde_json::Value;

use super::run_render::{items, text};

/// One line per edge and per lap, the latest first: `source  target  lap
/// outcome  what was read`. The lap is empty out of a loop; the latest line of an
/// edge whose target waits ends with the nodes it waits for.
pub(super) fn branch_lines(branches: &Value) -> String {
    let edges = items(&branches["edges"]).iter();
    edges.flat_map(edge_lines).collect()
}

fn edge_lines(edge: &Value) -> Vec<String> {
    let waits: Vec<&str> = items(&edge["waits_for"])
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let line = |(rank, lap): (usize, &Value)| {
        let mut read: Vec<String> = items(&lap["read"])
            .iter()
            .map(|r| match r["value"].as_str() {
                Some(value) => format!("{} = {value}", text(r, "field")),
                None => format!("{} not set", text(r, "field")),
            })
            .collect();
        read.extend(why(lap["reason"].as_str()).map(str::to_string));
        if rank == 0 && !waits.is_empty() {
            read.push(format!("waits for {}", waits.join(", ")));
        }
        let number = lap["lap"].as_i64().map(|n| n.to_string());
        format!(
            "{}\t{}\t{}\t{}\t{}\n",
            text(edge, "source_node"),
            text(edge, "target_node"),
            number.unwrap_or_default(),
            outcome(lap),
            read.join(", ")
        )
    };
    items(&edge["laps"]).iter().enumerate().map(line).collect()
}

/// The words of the interface (`outcomeText`, `readText`).
fn outcome(lap: &Value) -> &'static str {
    match lap["outcome"].as_str() {
        Some("taken") if lap["forced"] == true => "taken, forced",
        Some("taken") => "taken",
        Some("not_taken") => "not taken",
        Some("pending") => "not judged yet",
        _ => "cannot be judged",
    }
}

fn why(reason: Option<&str>) -> Option<&'static str> {
    Some(match reason? {
        "no_lap_left" => "no lap left",
        "loop_closed" => "loop closed",
        "cost_cap" => "cost cap reached",
        "missing_output" => "its output is gone",
        "pipeline_changed" => "the pipeline changed since",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn each_lap_is_a_line_with_what_was_read() {
        let read = json!([{ "field": "verdict", "value": "FAIL" }]);
        let lap = |lap: Option<i64>, outcome: &str, forced: bool, reason: Option<&str>| json!({ "lap": lap, "outcome": outcome, "forced": forced, "read": read, "reason": reason });
        let branches = json!({ "edges": [
            { "source_node": "tester", "target_node": "ship", "waits_for": ["docs"], "laps": [
                lap(Some(2), "taken", true, None), lap(Some(1), "not_taken", false, None),
            ] },
            { "source_node": "tester", "target_node": "coder", "waits_for": [], "laps": [
                lap(Some(2), "not_taken", false, Some("no_lap_left")),
            ] },
            { "source_node": "ship", "target_node": "end", "waits_for": [], "laps": [
                { "lap": null, "outcome": "pending", "forced": false, "read": [], "reason": null },
            ] },
        ] });
        assert_eq!(
            branch_lines(&branches),
            "tester\tship\t2\ttaken, forced\tverdict = FAIL, waits for docs\n\
             tester\tship\t1\tnot taken\tverdict = FAIL\n\
             tester\tcoder\t2\tnot taken\tverdict = FAIL, no lap left\n\
             ship\tend\t\tnot judged yet\t\n"
        );
    }
}
