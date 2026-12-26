//! A Run told as text, for the tests: one event per `> ` line, then everything it changed in the
//! projected [`RunState`].
//!
//! ```text
//! > node_started build#2 {"harness": "claude"}
//!   run: sessions_spawned 3
//!   nodes.build: harness claude, iter 2, started_at @4, status running
//! ```
//!
//! Event `n` happens at minute `n`, written `@n`. A payload may go on over the lines that start with
//! `>  `. A value at its default (null, false, 0, empty) is not written, and `no <key>` says that a
//! key got back to it. An event that changes nothing is followed by nothing.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Value};

use super::event::Event;
use super::projection::{is_stalled, project};
use super::state::RunState;

/// The minute an event happens at.
pub(crate) fn at(minute: usize) -> String {
    format!("2026-01-01T{:02}:{:02}:00.000Z", minute / 60, minute % 60)
}

/// The events of a journal: its lines that start with `>`.
pub(crate) fn events(journal: &str) -> Vec<Event> {
    let mut told: Vec<String> = Vec::new();
    for line in journal.lines() {
        match line.trim_start().strip_prefix('>') {
            Some(more) if more.starts_with("  ") => told.last_mut().unwrap().push_str(more),
            Some(event) => told.push(event.to_string()),
            None => {}
        }
    }
    let events = told.iter().enumerate();
    events.map(|(minute, told)| event(minute, told)).collect()
}

fn event(minute: usize, told: &str) -> Event {
    let (head, payload) = told.split_at(told.find('{').unwrap_or(told.len()));
    let mut words = head.split_whitespace();
    let kind = words.next().unwrap();
    let (node_id, iter) = match words.next().map(|node| node.split_once('#').ok_or(node)) {
        None => (None, None),
        Some(Err(node)) => (Some(node), None),
        Some(Ok((node, iter))) => (Some(node), Some(iter.parse().unwrap())),
    };
    Event {
        id: None,
        run_id: "run-1".into(),
        ts: at(minute),
        kind: serde_json::from_value(json!(kind)).unwrap_or_else(|e| panic!("{told}: {e}")),
        node_id: node_id.map(String::from),
        iter,
        payload: (!payload.is_empty())
            .then(|| serde_json::from_str(payload).unwrap_or_else(|e| panic!("{told}: {e}"))),
    }
}

/// The projected Run after the events of `journal`.
pub(crate) fn run(journal: &str) -> RunState {
    project(&events(journal)).expect("the journal starts with run_started")
}

/// The journal as it should read: its events, each followed by what it changed.
pub(crate) fn told(journal: &str) -> String {
    let events = events(journal);
    let mut before = Lines::new();
    let mut out = String::new();
    let mut seen = 0;
    for line in journal.lines().map(str::trim_start) {
        let Some(event) = line.strip_prefix('>') else {
            continue;
        };
        if !event.starts_with("  ") {
            if seen > 0 {
                out += &changes(&mut before, &events[..seen]);
            }
            seen += 1;
        }
        out += &format!("{line}\n");
    }
    out + &changes(&mut before, &events[..seen])
}

/// Each object of the projected Run by its path, with its keys and their values.
type Lines = BTreeMap<String, BTreeMap<String, String>>;

fn changes(before: &mut Lines, events: &[Event]) -> String {
    let named = events.iter().filter_map(|event| event.node_id.as_deref());
    let named: BTreeSet<&str> = named.collect();
    let after = project(events).map(|run| lines(&run, &named));
    let after = after.unwrap_or_default();
    let none = BTreeMap::new();
    let mut out = String::new();
    for path in before.keys().chain(after.keys()).collect::<BTreeSet<_>>() {
        let was = before.get(path).unwrap_or(&none);
        let is = after.get(path).unwrap_or(&none);
        if is.is_empty() {
            out += &format!("  no {path}\n");
            continue;
        }
        let keys = was.keys().chain(is.keys()).collect::<BTreeSet<_>>();
        let changed = keys.into_iter().filter(|key| was.get(*key) != is.get(*key));
        let changed = changed.map(|key| match is.get(key) {
            Some(value) => format!("{key} {value}"),
            None => format!("no {key}"),
        });
        let changed = changed.collect::<Vec<_>>().join(", ");
        if !changed.is_empty() {
            out += &format!("  {path}: {changed}\n");
        }
    }
    *before = after;
    out
}

/// What is on the wire, and what the scheduler and the guards read beside it. `named` are the nodes
/// the journal names: a node taken out to run again is no longer in the Run.
fn lines(run: &RunState, named: &BTreeSet<&str>) -> Lines {
    let mut seen = serde_json::to_value(run).unwrap();
    let mut open = run.open_region_ids();
    open.sort();
    let reset = named.iter().filter(|id| run.invalidated.contains(id));
    let reset: Vec<_> = reset.collect();
    seen["(derived)"] = json!({
        "stalled": is_stalled(run),
        "declared_wait": run.is_declared_wait(),
        "parked_by_routing": run.is_parked_by_routing(),
        "spawn_block": run.sandbox_spawn_block(),
        "open_regions": open,
        "invalidated": reset,
        "unreadable_entries": run.sandbox_raw_errors.entries,
        "unreadable_env": run.sandbox_raw_errors.env,
        "unreadable_image": run.sandbox_raw_errors.image,
    });
    for (id, node) in seen["nodes"].as_object_mut().unwrap() {
        node["completed_iters"] = json!(run.completed_iters(id));
        node["latest_completed_iter"] = json!(run.latest_completed_iter(id));
        // Its branch was not taken, and a lap it completed before still delivers.
        node["still_delivers"] = json!(run.is_pruned(id) && !run.delivers_nothing(id));
    }
    let out_of_the_run = named.iter().filter(|id| !run.nodes.contains_key(**id));
    let kept = out_of_the_run.map(|id| (id.to_string(), json!(run.completed_iters(id))));
    seen["(laps kept)"] = kept.collect();
    let mut out = Lines::new();
    walk("run", &seen, &mut out);
    out
}

fn walk(path: &str, value: &Value, out: &mut Lines) {
    let child = |key: &str| match path {
        "run" => key.to_string(),
        _ => format!("{path}.{key}"),
    };
    let name = path.rsplit('.').next().unwrap();
    for (key, value) in value.as_object().unwrap() {
        match value {
            Value::Object(fields) if !fields.is_empty() => walk(&child(key), value, out),
            Value::Array(items) if items.iter().any(Value::is_object) => {
                for (i, item) in items.iter().enumerate() {
                    walk(&format!("{}[{i}]", child(key)), item, out);
                }
            }
            // The id of an object kept under that id.
            Value::String(id) if key.ends_with("_id") && id == name => {}
            _ => {
                if let Some(value) = shown(value) {
                    let line = out.entry(path.to_string()).or_default();
                    line.insert(key.clone(), value);
                }
            }
        }
    }
}

/// The value as written, none when it is the default of its type.
fn shown(value: &Value) -> Option<String> {
    let minute = |ts: &str| {
        let time = ts.strip_prefix("2026-01-01T")?.strip_suffix(":00.000Z")?;
        let (hours, minutes) = time.split_once(':')?;
        Some(hours.parse::<usize>().ok()? * 60 + minutes.parse::<usize>().ok()?)
    };
    let plain = |text: &str| {
        let bare = |c: char| c.is_ascii_alphanumeric() || "_-./#:".contains(c);
        text.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/') && text.chars().all(bare)
    };
    match value {
        Value::Null | Value::Bool(false) => None,
        Value::Number(n) if n.as_f64() == Some(0.0) => None,
        Value::Array(items) if items.is_empty() => None,
        Value::Object(fields) if fields.is_empty() => None,
        Value::String(text) => Some(match minute(text) {
            Some(minute) => format!("@{minute}"),
            None if plain(text) => text.clone(),
            None => value.to_string(),
        }),
        _ => Some(value.to_string()),
    }
}

/// Fails with what the journal should read when it does not.
#[track_caller]
pub(crate) fn follow(journal: &str) {
    let journal: String = journal
        .lines()
        .skip_while(|line| line.trim().is_empty())
        .map(|line| format!("{}\n", line.trim_end()))
        .collect();
    let told = told(&journal);
    if journal.trim_end() != told.trim_end() {
        pretty_assertions::assert_str_eq!(told.trim_end(), journal.trim_end());
    }
}
