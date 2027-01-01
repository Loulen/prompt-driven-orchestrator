//! The draft written as YAML in the shape of a pipeline file: what a reader
//! recognises and edits back (`pdo pipeline draft show`). The draft holds the
//! pipeline as the editor reads it (JSON), every field stated; the file states
//! only what is set. So: a null, an empty list or map, a flag at its default
//! (`interactive: false`, `prompt_required: true`) and a port's default
//! `port_type: markdown` are left out, and the keys come in the file's order
//! (`id`, `name`, `type` first, then the editor's order; `nodes`, `edges`,
//! `loops`, `notes` last).
//!
//! The text is written as the editor writes a file (`frontend/src/lib/
//! yamlDump.ts`): double quotes, a list indented under its key, a short map of
//! scalars on one line (`{ node: a, port: out }`).
//!
//! The same goes inside a list (a null item is left out). The caller checks
//! that it reads back as the draft does: a field the reader would not default
//! the same way keeps the draft's plain writing.

use serde_json::Value;

/// The keys a mapping starts with, in this order.
const FIRST: [&str; 8] = [
    "id", "name", "type", "source", "target", "node", "port", "version",
];
/// The keys that come next, in the order the editor writes them
/// (`frontend/src/lib/serializePipeline.ts`), each mapping's own merged into
/// one list: a pipeline's, a node's, a loop's, a note's, a port's, an edge's.
/// Then any other key, by name.
const MIDDLE: [&str; 48] = [
    "prompt_required",
    "grid_size",
    "wait_for_started_nodes",
    "variables",
    "interactive",
    "isolated_worktree",
    "orchestrator",
    "on_demand",
    "free_live_artifacts",
    "live_artifacts",
    "interface_template",
    "auto_fail",
    "pin_harness",
    "agent_choice",
    "skills",
    "harnesses",
    "provisioning",
    "env",
    "kind",
    "members",
    "max_iter",
    "max_cost_usd",
    "over",
    "content",
    "required",
    "port_type",
    "frontmatter",
    "when",
    "else",
    "limit",
    "repeated",
    "mode",
    "waypoints",
    "target_side",
    "source_anchor",
    "target_anchor",
    "show_output_labels",
    "output_label_pos",
    "condition_label_pos",
    "below_nodes",
    "file",
    "sha256",
    "size",
    "prompt",
    "instructions",
    "inputs",
    "outputs",
    "view",
];
/// The keys a mapping ends with, in this order: the long lists of a pipeline.
const LAST: [&str; 4] = ["nodes", "edges", "loops", "notes"];
/// The flags whose `false` the reader does not recall by itself: an override
/// (`auto_fail`, `show_output_labels`) or a line the editor always writes
/// (`isolated_worktree`).
const STATED_FALSE: [&str; 3] = ["auto_fail", "isolated_worktree", "show_output_labels"];
/// A map of scalars with at most this many keys is written on one line.
const FLOW_KEYS: usize = 3;

/// The draft cut down to what a file states.
enum Tidy {
    Scalar(Value),
    List(Vec<Tidy>),
    Map(Vec<(String, Tidy)>),
}

/// `pipeline` (the editor's JSON) as the YAML of a file.
pub fn file_yaml(pipeline: &Value) -> String {
    let tidy = tidy(pipeline).unwrap_or(Tidy::Map(Vec::new()));
    let mut text = dump(&tidy, 0);
    text.push('\n');
    text
}

/// `value` without what a file leaves out; `None` when nothing is left.
fn tidy(value: &Value) -> Option<Tidy> {
    match value {
        Value::Null => None,
        Value::Array(items) => {
            let items: Vec<Tidy> = items.iter().filter_map(tidy).collect();
            (!items.is_empty()).then_some(Tidy::List(items))
        }
        Value::Object(map) => {
            let mut entries: Vec<(String, Tidy)> = map
                .iter()
                .filter(|(key, value)| !at_default(key, value))
                .filter_map(|(key, value)| Some((key.clone(), tidy(value)?)))
                .collect();
            entries.sort_by_key(|(key, _)| rank(key));
            (!entries.is_empty()).then_some(Tidy::Map(entries))
        }
        scalar => Some(Tidy::Scalar(scalar.clone())),
    }
}

/// Whether a file leaves `key: value` out, the reader recalling it as is.
fn at_default(key: &str, value: &Value) -> bool {
    match (key, value) {
        ("port_type", value) => value == "markdown",
        ("prompt_required", value) => value == &Value::Bool(true),
        (key, Value::Bool(false)) => !STATED_FALSE.contains(&key),
        _ => false,
    }
}

/// Where `key` goes: the first keys, the editor's next ones, the others by
/// name, then the last.
fn rank(key: &str) -> (u8, usize, String) {
    let at = |keys: &[&str]| keys.iter().position(|k| *k == key);
    match (at(&FIRST), at(&MIDDLE), at(&LAST)) {
        (Some(i), _, _) => (0, i, String::new()),
        (_, Some(i), _) => (1, i, String::new()),
        (_, _, Some(i)) => (3, i, String::new()),
        _ => (2, 0, key.to_string()),
    }
}

fn is_scalar(value: &Tidy) -> bool {
    matches!(value, Tidy::Scalar(_))
}

/// `value` at `indent` levels, as `yamlDump.ts` writes it: a map's first line
/// unindented (its caller places it), the next ones at `indent`. The file
/// itself (`indent` 0) is never a one-line map.
fn dump(value: &Tidy, indent: usize) -> String {
    let prefix = "  ".repeat(indent);
    match value {
        Tidy::Scalar(scalar) => scalar_text(scalar),
        Tidy::List(items) if items.iter().all(is_scalar) => {
            let items: Vec<String> = items.iter().map(|item| dump(item, 0)).collect();
            format!("[{}]", items.join(", "))
        }
        Tidy::List(items) => items
            .iter()
            .map(|item| {
                let child = dump(item, indent + 1);
                match child.split_once('\n') {
                    Some((first, rest)) if matches!(item, Tidy::Map(_)) => {
                        format!("{prefix}- {first}\n{rest}")
                    }
                    _ => format!("{prefix}- {child}"),
                }
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Tidy::Map(entries)
            if indent > 0
                && entries.len() <= FLOW_KEYS
                && entries.iter().all(|(_, v)| is_scalar(v)) =>
        {
            let inner: Vec<String> = entries
                .iter()
                .map(|(key, value)| format!("{}: {}", key_text(key), dump(value, 0)))
                .collect();
            format!("{{ {} }}", inner.join(", "))
        }
        Tidy::Map(entries) => entries
            .iter()
            .map(|(key, value)| {
                let key = key_text(key);
                let child = dump(value, indent + 1);
                match value {
                    Tidy::Map(_) if child.starts_with('{') => format!("{key}: {child}"),
                    Tidy::Map(_) => {
                        let (first, rest) = child.split_once('\n').unwrap_or((&child, ""));
                        let head = format!("{key}:\n  {prefix}{first}");
                        if rest.is_empty() {
                            head
                        } else {
                            format!("{head}\n{rest}")
                        }
                    }
                    Tidy::List(items) if !items.iter().all(is_scalar) => {
                        format!("{key}:\n{child}")
                    }
                    _ => format!("{key}: {child}"),
                }
            })
            .collect::<Vec<_>>()
            .join(&format!("\n{prefix}")),
    }
}

/// A scalar: a string bare when it reads back as itself, in double quotes
/// otherwise, and where `yamlDump.ts` quotes it.
fn scalar_text(value: &Value) -> String {
    match value {
        Value::String(text) if needs_quotes(text) => {
            serde_json::to_string(text).unwrap_or_default()
        }
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// A key: bare, or in double quotes as a string would be.
fn key_text(key: &str) -> String {
    scalar_text(&Value::String(key.to_string()))
}

fn needs_quotes(text: &str) -> bool {
    let editor_quotes = text.is_empty()
        || text.contains(['\n', ':', '#', '"', '[', ']', '{', '}', ','])
        || text.starts_with(['!', '&', '*', '|', '>', '@', '`', '%'])
        || text.starts_with(|c: char| c.is_ascii_digit())
        || matches!(text, "true" | "false" | "null");
    editor_quotes
        || text.trim() != text
        || serde_yaml::from_str::<serde_yaml::Value>(text).ok()
            != Some(serde_yaml::Value::String(text.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_draft_reads_as_a_file_its_keys_in_the_editors_order_its_unset_fields_left_out() {
        let pipeline = json!({
            "edges": [{"target": {"port": "in", "node": "b"}, "source": {"port": "out", "node": "a"}, "when": null, "repeated": false}],
            "name": "flow",
            "loops": [],
            "variables": {},
            "prompt_required": true,
            "nodes": [{
                "view": {"x": 10, "y": 20},
                "type": "agent",
                "name": "A",
                "id": "a",
                "inputs": [],
                "interactive": false,
                "isolated_worktree": false,
                "auto_fail": false,
                "outputs": [{"port_type": "markdown", "name": "out", "frontmatter": null},
                            {"port_type": "json", "name": "data"}],
                "env": {},
                "skills": [{"id": "s1", "name": "Review: strict"}],
            }],
            "version": "1.0",
        });
        assert_eq!(
            file_yaml(&pipeline),
            r#"name: flow
version: "1.0"
nodes:
  - id: a
    name: A
    type: agent
    isolated_worktree: false
    auto_fail: false
    skills:
      - { id: s1, name: "Review: strict" }
    outputs:
      - { name: out }
      - { name: data, port_type: json }
    view: { x: 10, y: 20 }
edges:
  - source: { node: a, port: out }
    target: { node: b, port: in }
"#
        );
    }

    #[test]
    fn a_string_that_would_read_as_something_else_is_quoted() {
        for text in ["1.0", "yes", "~", " padded", "- item", "true", "a: b", ""] {
            let yaml = file_yaml(&json!({ "name": text }));
            let read: serde_yaml::Value = serde_yaml::from_str(&yaml).unwrap();
            assert_eq!(
                read["name"],
                serde_yaml::Value::String(text.into()),
                "{text:?} -> {yaml}"
            );
        }
        assert_eq!(
            file_yaml(&json!({"name": "plain words"})),
            "name: plain words\n"
        );
    }

    #[test]
    fn nested_lists_and_maps_read_back_as_the_draft() {
        let pipeline = json!({
            "name": "flow",
            "variables": {"topic": "x", "limits": {"type": "int", "default": 3}},
            "nodes": [{
                "id": "a", "type": "agent",
                "outputs": [{"name": "out", "frontmatter": {"verdict": {"type": "enum", "allowed": ["ok", "ko"]}}}],
                "env": {"A": "1", "B": "two", "C": "3", "D": "4"},
            }],
            "edges": [{"source": {"node": "a", "port": "out"}, "target": {"node": "b", "port": "in"},
                       "mode": "manual", "waypoints": [{"x": 1, "y": 2}, {"x": 3, "y": 4}]}],
            "loops": [{"id": "l", "kind": "bounded", "members": ["a", "b"], "max_iter": 3}],
        });
        let read: serde_yaml::Value = serde_yaml::from_str(&file_yaml(&pipeline)).unwrap();
        let expected: serde_yaml::Value = serde_yaml::to_value(&pipeline).unwrap();
        assert_eq!(read, expected);
    }
}
