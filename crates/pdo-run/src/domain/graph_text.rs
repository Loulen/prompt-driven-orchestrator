//! A pipeline as text, for the tests: one line per edge, and what an edge cannot say.
//!
//! ```text
//! start -> build
//! build -> check
//! check -> build when {"verdict": {"eq": "FAIL"}}
//! check.review+notes -> end.result else because "stopped at {iter}"
//! notes -> report repeated
//! loop {"id": "fix", "kind": "bounded", "members": ["build", "check"], "max_iter": 3}
//! node {"id": "aside", "on_demand": true}
//! set {"variables": {"MAX": 3}}
//! ```
//!
//! Shared by the unit tests and by `tests/use_cases`.

use serde_json::{json, Value};

/// The pipeline file of a graph.
pub(crate) fn pipeline(graph: &str) -> Value {
    let mut nodes: Vec<Value> = Vec::new();
    let (mut edges, mut loops) = (Vec::new(), Vec::new());
    let mut file = json!({ "name": "played", "version": "1.0" });
    let parsed = |text: &str| -> Value {
        serde_json::from_str(text).unwrap_or_else(|e| panic!("{text}: {e}"))
    };
    let lines = || graph.lines().map(str::trim).filter(|l| !l.is_empty());
    for line in lines() {
        if let Some(node) = line.strip_prefix("node ") {
            nodes.push(parsed(node));
        } else if let Some(region) = line.strip_prefix("loop ") {
            loops.push(parsed(region));
        } else if let Some(fields) = line.strip_prefix("set ") {
            let fields = parsed(fields).as_object().unwrap().clone();
            file.as_object_mut().unwrap().extend(fields);
        }
    }
    let alone: Vec<_> = nodes
        .iter()
        .map(|n| n["id"].as_str().unwrap().to_string())
        .collect();
    let mut declare = |id: &str, ports: &[&str]| {
        let at = nodes.iter().position(|n| n["id"] == id).unwrap_or_else(|| {
            nodes.push(json!({ "id": id }));
            nodes.len() - 1
        });
        let node = nodes[at].as_object_mut().unwrap();
        let kind = if ["start", "end"].contains(&id) {
            id
        } else {
            "agent"
        };
        node.entry("name").or_insert(json!(id));
        node.entry("type").or_insert(json!(kind));
        if id == "end" {
            node.insert("inputs".into(), json!([{ "name": "result" }]));
        }
        if kind == "agent" && node["type"] != "switch" && node["type"] != "loop" {
            node.entry("isolated_worktree").or_insert(json!(false));
        }
        if id == "start" {
            node.insert("outputs".into(), json!([{ "name": "user_prompt" }]));
        }
        let outputs = node.entry("outputs").or_insert(json!([]));
        for port in ports {
            let outputs = outputs.as_array_mut().unwrap();
            if !outputs.iter().any(|known| known["name"] == *port) {
                outputs.push(json!({ "name": port }));
            }
        }
    };
    declare("start", &[]);
    for id in alone {
        declare(&id, &[]);
    }
    for line in lines() {
        let Some((from, rest)) = line.split_once(" -> ") else {
            continue;
        };
        let (to, mut rest) = rest.split_once(' ').unwrap_or((rest, ""));
        let end = |end: &'static str, id: &str| if id == "end" { "result" } else { end };
        let first = if from == "start" {
            "user_prompt"
        } else {
            "out"
        };
        let (from, ports) = from.split_once('.').unwrap_or((from, first));
        let (to, port) = to.split_once('.').unwrap_or((to, end("in", to)));
        let ports: Vec<_> = ports.split('+').collect();
        declare(from, &ports);
        declare(to, if to == "end" { &[] } else { &["out"] });
        let mut edge = json!({ "source": { "node": from, "ports": ports },
                               "target": { "node": to, "port": port } });
        if let Some((guard, reason)) = rest.split_once("because ") {
            edge["reason"] = parsed(reason);
            rest = guard.trim();
        }
        match rest.split_once(' ') {
            Some(("when", clause)) => edge["when"] = parsed(clause),
            _ if ["else", "repeated"].contains(&rest) => edge[rest] = json!(true),
            _ => assert_eq!(rest, "", "{line}"),
        }
        edges.push(edge);
    }
    file["nodes"] = json!(nodes);
    file["edges"] = json!(edges);
    file["loops"] = json!(loops);
    file
}
