//! The text the Run and node commands print: one tab-separated line per item,
//! the daemon's JSON with `--json`. Pure, tested below.

use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result};
use serde_json::Value;

pub(super) fn text(v: &Value, key: &str) -> String {
    match &v[key] {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

pub(super) fn items(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

/// What a forced route adds to its line: `, which waits for docs, tests`, the
/// nodes its target waits for; nothing when it waits for none.
pub(super) fn waits(answer: &Value) -> String {
    let nodes: Vec<&str> = items(&answer["waits_for"])
        .iter()
        .filter_map(Value::as_str)
        .collect();
    if nodes.is_empty() {
        return String::new();
    }
    format!(", which waits for {}", nodes.join(", "))
}

/// What a command on the routing did, after its line: ` (run completed)`, the
/// state it left the Run in; or, when it changed nothing, that and why. Empty for
/// an answer without `run_status`.
pub(super) fn effect(answer: &Value) -> String {
    let Some(status) = answer["run_status"].as_str() else {
        return String::new();
    };
    if answer["noop"] == true {
        let reason = text(answer, "reason");
        return format!(": nothing started, run still {status}: {reason}");
    }
    format!(" (run {status})")
}

/// The nodes of a Run's detail, sorted by id: `id  status  iter`.
pub(super) fn node_lines(run: &Value) -> String {
    let mut nodes: Vec<(&String, &Value)> = run["nodes"]
        .as_object()
        .map(|m| m.iter().collect())
        .unwrap_or_default();
    nodes.sort_by_key(|(id, _)| id.as_str());
    let mut out = format!(
        "{}\t{}\t{}\t{}\n",
        text(run, "run_id"),
        text(run, "status"),
        text(run, "pipeline_name"),
        text(run, "name"),
    );
    for (id, node) in nodes {
        out.push_str(&format!(
            "  {id}\t{}\titer {}\n",
            text(node, "status"),
            text(node, "iter")
        ));
    }
    out
}

/// A Run's event log: `ts  kind  node  iter  actor`, then what the event
/// says when it says more (a Runner's Affectation: where and how its clone
/// went; a wait: its cause; a lift: its source; a command: its name, and for
/// a recover its mechanism and why it fell back).
pub(super) fn event_lines(events: &Value, names: &ActorNames) -> String {
    items(events)
        .iter()
        .map(|e| {
            let mut line = format!(
                "{}\t{}\t{}\t{}\t{}",
                text(e, "ts"),
                text(e, "kind"),
                text(e, "node_id"),
                text(e, "iter"),
                actor_label(&e["payload"]["actor"], names)
            );
            if let Some(detail) = event_detail(e) {
                line.push('\t');
                line.push_str(&detail);
            }
            line.push('\n');
            line
        })
        .collect()
}

/// What an event says beyond its columns, when it says more.
fn event_detail(e: &Value) -> Option<String> {
    let p = &e["payload"];
    match e["kind"].as_str()? {
        "run_assigned" => assignment_detail(p),
        "node_awaiting_user" => p["cause"].as_str().map(|cause| format!("cause {cause}")),
        "node_resumed" => p["source"]
            .as_str()
            .map(|source| format!("source {source}")),
        "command_issued" => command_detail(p),
        _ => None,
    }
}

/// What a `command_issued` says: its command, then the mechanism a
/// `recover_node` chose and the reason of its fallback, when it has them
/// (CORE-528).
fn command_detail(p: &Value) -> Option<String> {
    let mut detail = p["command"].as_str()?.to_string();
    if let Some(mechanism) = p["mechanism"].as_str() {
        detail.push_str(&format!(", mechanism {mechanism}"));
    }
    if let Some(reason) = p["reason"].as_str() {
        detail.push_str(&format!(", reason: {reason}"));
    }
    Some(detail)
}

/// What a `run_assigned` says: `on <Runner>, cloned in 0.74 s, its reference
/// repository fetched`, each part when the journal has it; `on the embedded
/// Runner` for a relaunch there (`runner: null`), and the Runner it was
/// relaunched from. The loss of its Runner (`lost`) and its return (`back`)
/// say only that: the clone they repeat is the Affectation's.
fn assignment_detail(p: &Value) -> Option<String> {
    let runner = match p["runner_name"].as_str().or(p["runner"].as_str()) {
        Some(runner) => runner,
        None if p["runner"].is_null() && p.get("runner").is_some() => "the embedded Runner",
        None => return None,
    };
    if let Some(lost) = p["lost"].as_str() {
        return Some(format!("{runner} lost: {lost}"));
    }
    if p["back"].as_bool() == Some(true) {
        return Some(format!("{runner} back"));
    }
    let mut detail = format!("on {runner}");
    if let Some(from) = p["relaunch_of"].as_str() {
        detail.push_str(&format!(", relaunched from {from}"));
    }
    if let Some(ms) = p["prepared_in_ms"].as_u64() {
        detail.push_str(&format!(", cloned in {:.2} s", ms as f64 / 1000.0));
    }
    if let Some(reference) = p["reference"].as_str() {
        detail.push_str(&format!(", its reference repository {reference}"));
    }
    Some(detail)
}

/// The display names of Actors, keyed by the Actor's JSON.
pub(super) type ActorNames = std::collections::HashMap<String, String>;

/// The distinct Actors the events name (`payload.actor`), in order of first
/// appearance: what to ask the display names of.
pub(super) fn event_actors(events: &Value) -> Vec<Value> {
    let mut actors: Vec<Value> = Vec::new();
    for actor in items(events).iter().map(|e| &e["payload"]["actor"]) {
        if actor.is_object() && !actors.contains(actor) {
            actors.push(actor.clone());
        }
    }
    actors
}

/// `actors` with the names `displays` gives them (the answer of `POST
/// /actors/display`, one entry per Actor, `null` when none names it).
pub(super) fn actor_names(actors: &[Value], displays: &Value) -> ActorNames {
    actors
        .iter()
        .zip(items(&displays["displays"]))
        .filter_map(|(actor, display)| {
            let name = display["name"].as_str()?;
            Some((actor.to_string(), name.to_string()))
        })
        .collect()
}

/// Who made an event: its Actor's display name, else its id (an Agent by its
/// node, a Trigger by its id); empty for an event no Actor made.
fn actor_label(actor: &Value, names: &ActorNames) -> String {
    if !actor.is_object() {
        return String::new();
    }
    if let Some(name) = names.get(&actor.to_string()) {
        return name.clone();
    }
    match actor["kind"].as_str() {
        Some("identified") => text(actor, "id"),
        Some("agent") => format!("agent:{}", text(actor, "node_id")),
        Some("trigger") => format!("trigger:{}", text(actor, "trigger_id")),
        Some(kind) => kind.to_string(),
        None => String::new(),
    }
}

/// The cost of Runs: `run_id  usd` (`?` unknown, `≥` a lower bound).
pub(super) fn cost_lines(costs: &Value) -> String {
    items(&costs["runs"])
        .iter()
        .map(|r| {
            let cost = &r["cost"];
            let usd = match cost["usd"].as_f64() {
                None => "?".to_string(),
                Some(usd) if cost["partial"] == true => format!("≥{usd:.2}"),
                Some(usd) => format!("{usd:.2}"),
            };
            format!("{}\t{usd}\n", text(r, "run_id"))
        })
        .collect()
}

/// A Run's refs: `id  sha  label`.
pub(super) fn ref_lines(refs: &Value) -> String {
    items(&refs["refs"])
        .iter()
        .map(|r| {
            let sha = r["sha"].as_str().unwrap_or("-");
            format!("{}\t{sha}\t{}\n", text(r, "id"), text(r, "label"))
        })
        .collect()
}

/// The hits of a transcript search: `node  iter  #index  excerpt`, then a
/// line when more entries match than the hits carry.
pub(super) fn search_lines(found: &Value) -> String {
    let mut out: String = items(&found["hits"])
        .iter()
        .map(|h| {
            let hit = &h["hit"];
            let snippet = &hit["snippet"];
            let who = match hit["kind"].as_str() {
                Some("tool") => text(hit, "name"),
                _ => text(hit, "speaker"),
            };
            format!(
                "{}\t{}\t#{}\t{who}\t{}[{}]{}\n",
                text(h, "node_id"),
                text(h, "iter"),
                text(hit, "index"),
                text(snippet, "before"),
                text(snippet, "matched"),
                text(snippet, "after"),
            )
        })
        .collect();
    let shown = items(&found["hits"]).len();
    if let Some(matched) = found["matched"].as_u64() {
        if matched as usize > shown {
            out.push_str(&format!("… {matched} matches, {shown} shown\n"));
        }
    }
    out
}

/// A transcript page: `#index  speaker or tool  text`.
pub(super) fn transcript_lines(page: &Value) -> String {
    items(&page["entries"])
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let index = e["index"].as_u64().map_or(i.to_string(), |n| n.to_string());
            let who = e["name"]
                .as_str()
                .or_else(|| e["speaker"].as_str())
                .or_else(|| e["role"].as_str())
                .or_else(|| e["kind"].as_str())
                .unwrap_or_default();
            let body = e["text"]
                .as_str()
                .or_else(|| e["summary"].as_str())
                .unwrap_or_default()
                .replace('\n', " ");
            format!("#{index}\t{who}\t{body}\n")
        })
        .collect()
}

/// What retrying a node would invalidate, then the live sessions it would end,
/// if any.
pub(super) fn retry_preview_line(node_id: &str, preview: &Value) -> String {
    let downstream: Vec<String> = items(&preview["downstream"])
        .iter()
        .filter_map(|n| n.as_str().map(str::to_string))
        .collect();
    let mut said = if downstream.is_empty() {
        format!("retrying {node_id} invalidates nothing downstream\n")
    } else {
        format!(
            "retrying {node_id} invalidates {} ({} with artifacts)\n",
            downstream.join(", "),
            text(preview, "affected_count")
        )
    };
    let ended: Vec<String> = items(&preview["sessions_ended"])
        .iter()
        .map(|s| format!("{} iter {}", text(s, "node_id"), text(s, "iter")))
        .collect();
    if !ended.is_empty() {
        said.push_str(&format!(
            "it ends the live session of {}\n",
            ended.join(", ")
        ));
    }
    said
}

/// What a `purge_caches` freed, then one line per directory it could not
/// remove; for a Run on a provided Runner, the same there, or why it was not
/// done.
pub(super) fn purged_line(run_id: &str, report: &Value) -> String {
    let mut line = format!("{run_id}: {}", freed(report));
    if let Some(runner) = report.get("runner").filter(|r| r.is_object()) {
        let name = runner["runner"].as_str().unwrap_or_default();
        if runner["done"].as_bool().unwrap_or(false) {
            line.push_str(&format!("\non Runner `{name}`: {}", freed(runner)));
        } else {
            line.push_str(&format!(
                "\non Runner `{name}`: not purged ({})",
                runner["reason"].as_str().unwrap_or("no reason given")
            ));
        }
    }
    line
}

/// What one purge freed, then one line per directory it could not remove.
fn freed(report: &Value) -> String {
    let bytes = report["bytes_freed"].as_u64().unwrap_or(0);
    let mut line = format!(
        "{} freed in {} build cache(s)",
        super::reap::human_bytes(bytes),
        items(&report["purged"]).len()
    );
    for error in items(&report["errors"]) {
        line.push_str(&format!(
            "\n  not purged: {}",
            error.as_str().unwrap_or_default()
        ));
    }
    line
}

/// `bytes` into `output`, else onto stdout as they are.
pub(super) fn write_bytes(bytes: &[u8], output: Option<&Path>) -> Result<()> {
    match output {
        Some(path) => {
            std::fs::write(path, bytes).with_context(|| format!("cannot write {}", path.display()))
        }
        None => {
            let mut out = std::io::stdout().lock();
            out.write_all(bytes).context("cannot write to stdout")?;
            out.flush().context("cannot write to stdout")
        }
    }
}

/// A `--max-cost` value: a dollar amount, or `None` for `none` (remove the cap).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CostCap(pub Option<f64>);

/// `--max-cost`'s parser: `none`, or a number. Whether the amount is above 0
/// is the daemon's call, so the CLI answers its words.
pub(super) fn cost_cap(raw: &str) -> std::result::Result<CostCap, String> {
    let raw = raw.trim();
    if raw.eq_ignore_ascii_case("none") {
        return Ok(CostCap(None));
    }
    raw.trim_start_matches('$')
        .parse::<f64>()
        .ok()
        .filter(|usd| usd.is_finite())
        .map(|usd| CostCap(Some(usd)))
        .ok_or_else(|| format!("`{raw}` is not an amount in dollars nor `none`"))
}

/// `pdo run resume`'s line: a Run set aside says where it resumes.
pub(super) fn resumed_line(run_id: &str, answer: &Value) -> String {
    let on = answer["set_aside"]["runner_name"]
        .as_str()
        .unwrap_or("a Runner");
    match answer["set_aside"]["phase"].as_str() {
        Some("resuming") => format!("{run_id} resuming on {on}"),
        Some("waiting") => format!("{run_id} waits for a Runner to resume"),
        _ => format!("{run_id} resumed{}", effect(answer)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_forced_route_says_the_nodes_its_target_waits_for() {
        let held = json!({ "ok": true, "noop": true, "waits_for": ["docs", "tests"] });
        assert_eq!(waits(&held), ", which waits for docs, tests");
        assert_eq!(waits(&json!({ "ok": true, "spawned": [] })), "");
    }

    #[test]
    fn a_command_says_the_state_it_left_the_run_in_or_why_nothing_started() {
        let routed = json!({ "ok": true, "run_status": "completed", "reason": "run completed" });
        assert_eq!(effect(&routed), " (run completed)");
        let closed = json!({
            "ok": true, "run_status": "awaiting_user", "noop": true, "reason": "loop 'l' is closed"
        });
        assert_eq!(
            effect(&closed),
            ": nothing started, run still awaiting_user: loop 'l' is closed"
        );
        assert_eq!(resumed_line("r1", &json!({ "ok": true })), "r1 resumed");
    }

    #[test]
    fn a_purge_says_what_it_freed_and_what_it_could_not_remove() {
        let report = json!({
            "bytes_freed": 3 * 1024 * 1024,
            "purged": ["/r/worktree/target", "/r/repos/web/target"],
            "errors": ["/r/worktree/locked: Permission denied"]
        });
        assert_eq!(
            purged_line("r1", &report),
            "r1: 3.0 MB freed in 2 build cache(s)\n  not purged: /r/worktree/locked: Permission denied"
        );
        assert_eq!(
            purged_line(
                "r1",
                &json!({ "bytes_freed": 0, "purged": [], "errors": [] })
            ),
            "r1: 0 B freed in 0 build cache(s)"
        );
    }

    #[test]
    fn a_purge_on_a_provided_runner_says_what_it_freed_there_or_why_not() {
        let mut report = json!({
            "bytes_freed": 0, "purged": [], "errors": [],
            "runner": {
                "runner": "Test Runner", "done": true,
                "bytes_freed": 2048, "purged": ["/clone/target"], "errors": []
            }
        });
        assert_eq!(
            purged_line("r1", &report),
            "r1: 0 B freed in 0 build cache(s)\non Runner `Test Runner`: 2.0 KB freed in 1 build cache(s)"
        );
        report["runner"] = json!({
            "runner": "Test Runner", "done": false,
            "reason": "it speaks protocol 2", "bytes_freed": 0, "purged": [], "errors": []
        });
        assert_eq!(
            purged_line("r1", &report),
            "r1: 0 B freed in 0 build cache(s)\non Runner `Test Runner`: not purged (it speaks protocol 2)"
        );
    }

    #[test]
    fn a_run_shows_its_nodes_sorted() {
        let run = json!({
            "run_id": "r1", "status": "running", "pipeline_name": "p", "name": null,
            "nodes": {
                "b": { "status": "pending", "iter": 1 },
                "a": { "status": "completed", "iter": 2 }
            }
        });
        assert_eq!(
            node_lines(&run),
            "r1\trunning\tp\t\n  a\tcompleted\titer 2\n  b\tpending\titer 1\n"
        );
    }

    #[test]
    fn an_event_is_one_line() {
        let events = json!([
            { "ts": "t0", "kind": "run_started", "node_id": null, "iter": null },
            { "ts": "t1", "kind": "node_started", "node_id": "a", "iter": 1 }
        ]);
        assert_eq!(
            event_lines(&events, &ActorNames::new()),
            "t0\trun_started\t\t\t\nt1\tnode_started\ta\t1\t\n"
        );
    }

    #[test]
    fn an_affectation_says_how_its_runner_cloned_the_run() {
        let events = json!([
            { "ts": "t0", "kind": "run_assigned", "node_id": null, "iter": null,
              "payload": { "runner": "8f1c", "runner_name": "docker-1",
                           "prepared_in_ms": 740, "reference": "fetched" } },
            { "ts": "t1", "kind": "run_assigned", "node_id": null, "iter": null,
              "payload": { "runner": "8f1c" } },
            { "ts": "t2", "kind": "run_assigned", "node_id": null, "iter": null,
              "payload": { "runner": null, "relaunch_of": "8f1c" } },
            { "ts": "t3", "kind": "run_assigned", "node_id": null, "iter": null,
              "payload": { "runner": "b2", "runner_name": "B", "relaunch_of": "8f1c" } }
        ]);
        assert_eq!(
            event_lines(&events, &ActorNames::new()),
            "t0\trun_assigned\t\t\t\ton docker-1, cloned in 0.74 s, its reference repository fetched\n\
             t1\trun_assigned\t\t\t\ton 8f1c\n\
             t2\trun_assigned\t\t\t\ton the embedded Runner, relaunched from 8f1c\n\
             t3\trun_assigned\t\t\t\ton B, relaunched from 8f1c\n"
        );
    }

    #[test]
    fn the_loss_of_a_runner_and_its_return_do_not_read_as_an_affectation() {
        let events = json!([
            { "ts": "t0", "kind": "run_assigned", "node_id": null, "iter": null,
              "payload": { "runner": "8f1c", "runner_name": "Test Runner",
                           "prepared_in_ms": 50, "reference": "created",
                           "lost": "its process exited" } },
            { "ts": "t1", "kind": "run_assigned", "node_id": null, "iter": null,
              "payload": { "runner": "8f1c", "runner_name": "Test Runner",
                           "prepared_in_ms": 50, "back": true } }
        ]);
        assert_eq!(
            event_lines(&events, &ActorNames::new()),
            "t0\trun_assigned\t\t\t\tTest Runner lost: its process exited\n\
             t1\trun_assigned\t\t\t\tTest Runner back\n"
        );
    }

    #[test]
    fn a_recover_says_its_mechanism_and_why_it_fell_back() {
        let events = json!([
            { "ts": "t0", "kind": "command_issued", "node_id": "w", "iter": 1,
              "payload": { "command": "recover_node", "mechanism": "reattach", "reason": null } },
            { "ts": "t1", "kind": "command_issued", "node_id": "w", "iter": 1,
              "payload": { "command": "recover_node", "mechanism": "restart_with_artifacts",
                           "reason": "conversation absent from the daemon" } },
            { "ts": "t2", "kind": "command_issued", "node_id": "w", "iter": 1,
              "payload": { "command": "restart_node" } }
        ]);
        assert_eq!(
            event_lines(&events, &ActorNames::new()),
            "t0\tcommand_issued\tw\t1\t\trecover_node, mechanism reattach\n\
             t1\tcommand_issued\tw\t1\t\trecover_node, mechanism restart_with_artifacts, reason: conversation absent from the daemon\n\
             t2\tcommand_issued\tw\t1\t\trestart_node\n"
        );
    }

    #[test]
    fn a_wait_says_its_cause_and_a_lift_its_source() {
        let events = json!([
            { "ts": "t0", "kind": "node_awaiting_user", "node_id": "a", "iter": 1,
              "payload": { "cause": "turn_ended" } },
            { "ts": "t1", "kind": "node_resumed", "node_id": "a", "iter": 1,
              "payload": { "source": "agent_resumed" } },
            { "ts": "t2", "kind": "node_resumed", "node_id": "a", "iter": 1,
              "payload": { "source": "reply", "actor": { "kind": "local_operator" } } },
            { "ts": "t3", "kind": "node_resumed", "node_id": "a", "iter": 1, "payload": {} }
        ]);
        assert_eq!(
            event_lines(&events, &ActorNames::new()),
            "t0\tnode_awaiting_user\ta\t1\t\tcause turn_ended\n\
             t1\tnode_resumed\ta\t1\t\tsource agent_resumed\n\
             t2\tnode_resumed\ta\t1\tlocal_operator\tsource reply\n\
             t3\tnode_resumed\ta\t1\t\n"
        );
    }

    #[test]
    fn an_event_shows_who_made_it_by_name_else_by_id() {
        let alice = json!({ "kind": "identified", "namespace": "test", "id": "alice" });
        let bob = json!({ "kind": "identified", "namespace": "test", "id": "bob" });
        let events = json!([
            { "ts": "t0", "kind": "node_taken_over", "node_id": "a", "iter": 1,
              "payload": { "source": "pty", "actor": bob } },
            { "ts": "t1", "kind": "command_issued", "node_id": "a", "iter": 1,
              "payload": { "command": "retry", "actor": alice } },
            { "ts": "t2", "kind": "node_stopped", "node_id": "a", "iter": 1,
              "payload": { "actor": { "kind": "agent", "run_id": "r", "node_id": "boss" } } },
            { "ts": "t3", "kind": "node_resumed", "node_id": "a", "iter": 1,
              "payload": { "actor": alice } },
            { "ts": "t4", "kind": "node_completed", "node_id": "a", "iter": 1,
              "payload": { "actor": { "kind": "local_operator" } } }
        ]);
        let actors = event_actors(&events);
        assert_eq!(actors.len(), 4, "each Actor asked once: {actors:?}");
        assert_eq!(actors[0], bob);
        let names = actor_names(
            &actors,
            &json!({ "displays": [null, { "name": "Alice", "avatar_url": null }, null, null] }),
        );
        let actors_shown: Vec<String> = event_lines(&events, &names)
            .lines()
            .map(|line| line.split('\t').nth(4).unwrap().to_string())
            .collect();
        assert_eq!(
            actors_shown,
            ["bob", "Alice", "agent:boss", "Alice", "local_operator"]
        );
    }

    #[test]
    fn a_cost_is_unknown_exact_or_a_lower_bound() {
        let costs = json!({ "runs": [
            { "run_id": "r1" },
            { "run_id": "r2", "cost": { "usd": 1.5, "partial": false } },
            { "run_id": "r3", "cost": { "usd": 0.25, "partial": true } }
        ]});
        assert_eq!(cost_lines(&costs), "r1\t?\nr2\t1.50\nr3\t≥0.25\n");
    }

    #[test]
    fn a_ref_without_sha_shows_a_dash() {
        let refs = json!({ "refs": [
            { "id": "fork", "sha": "abc", "label": "fork point" },
            { "id": "tip", "sha": null, "label": "tip" }
        ]});
        assert_eq!(ref_lines(&refs), "fork\tabc\tfork point\ntip\t-\ttip\n");
    }

    #[test]
    fn a_search_hit_marks_the_match_and_counts_the_rest() {
        let found = json!({
            "hits": [{ "node_id": "a", "iter": 1, "hit": {
                "kind": "message", "index": 3, "speaker": "assistant",
                "snippet": { "before": "the ", "matched": "word", "after": " here" }
            }}],
            "matched": 4
        });
        assert_eq!(
            search_lines(&found),
            "a\t1\t#3\tassistant\tthe [word] here\n… 4 matches, 1 shown\n"
        );
    }

    #[test]
    fn a_retry_preview_names_what_it_invalidates() {
        assert_eq!(
            retry_preview_line("a", &json!({ "downstream": [], "affected_count": 0 })),
            "retrying a invalidates nothing downstream\n"
        );
        assert_eq!(
            retry_preview_line(
                "a",
                &json!({ "downstream": ["b", "c"], "affected_count": 1 })
            ),
            "retrying a invalidates b, c (1 with artifacts)\n"
        );
    }

    #[test]
    fn a_retry_preview_names_the_live_sessions_it_ends() {
        assert_eq!(
            retry_preview_line(
                "a",
                &json!({ "downstream": ["b"], "affected_count": 0, "sessions_ended": [
                    { "node_id": "b", "iter": 1 }, { "node_id": "b", "iter": 3 }
                ]})
            ),
            "retrying a invalidates b (0 with artifacts)\n\
             it ends the live session of b iter 1, b iter 3\n"
        );
    }

    #[test]
    fn a_transcript_entry_is_one_line() {
        let page = json!({ "entries": [
            { "index": 0, "speaker": "user", "text": "hello\nthere" },
            { "index": 1, "name": "Bash", "summary": "ls" }
        ]});
        assert_eq!(
            transcript_lines(&page),
            "#0\tuser\thello there\n#1\tBash\tls\n"
        );
    }
}
