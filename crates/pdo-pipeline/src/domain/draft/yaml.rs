//! The draft written as YAML in the shape of a pipeline file: what a reader
//! recognises and edits back (`pdo pipeline draft show`). The draft holds the
//! pipeline as the editor reads it (JSON), every field stated; the file states
//! only what is set. So: a null, an empty list or map, and a port's default
//! `port_type: markdown` are left out, and the keys come in the file's order
//! (`id`, `name`, `type` first; `nodes`, `edges`, `loops`, `notes` last).
//!
//! The same goes inside a list (a null item is left out). The caller checks
//! that it reads back as the draft does: a field the reader would not default
//! the same way keeps the draft's plain writing.

use serde_json::Value;
use serde_yaml::{Mapping, Value as Yaml};

/// The keys a mapping starts with, in this order.
const FIRST: [&str; 8] = [
    "id", "name", "type", "source", "target", "node", "port", "version",
];
/// The keys a mapping ends with, in this order: the long lists of a pipeline.
const LAST: [&str; 4] = ["nodes", "edges", "loops", "notes"];

/// `pipeline` (the editor's JSON) as the YAML of a file.
pub fn file_yaml(pipeline: &Value) -> Result<String, serde_yaml::Error> {
    serde_yaml::to_string(&tidy(pipeline).unwrap_or(Yaml::Mapping(Mapping::new())))
}

/// `value` without what a file leaves out; `None` when nothing is left.
fn tidy(value: &Value) -> Option<Yaml> {
    match value {
        Value::Null => None,
        Value::Array(items) => {
            let items: Vec<Yaml> = items.iter().filter_map(tidy).collect();
            (!items.is_empty()).then_some(Yaml::Sequence(items))
        }
        Value::Object(map) => {
            let mut entries: Vec<(&String, Yaml)> = map
                .iter()
                .filter(|(key, value)| !(key.as_str() == "port_type" && value == &"markdown"))
                .filter_map(|(key, value)| Some((key, tidy(value)?)))
                .collect();
            entries.sort_by_key(|(key, _)| rank(key));
            let mapping: Mapping = entries
                .into_iter()
                .map(|(key, value)| (Yaml::String(key.clone()), value))
                .collect();
            (!mapping.is_empty()).then_some(Yaml::Mapping(mapping))
        }
        scalar => serde_yaml::to_value(scalar).ok(),
    }
}

/// Where `key` goes: the first keys, then the rest by name, then the last.
fn rank(key: &str) -> (u8, usize, String) {
    if let Some(i) = FIRST.iter().position(|k| *k == key) {
        return (0, i, String::new());
    }
    if let Some(i) = LAST.iter().position(|k| *k == key) {
        return (2, i, String::new());
    }
    (1, 0, key.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_draft_reads_as_a_file_its_keys_in_order_its_unset_fields_left_out() {
        let pipeline = json!({
            "edges": [{"target": {"port": "in", "node": "b"}, "source": {"port": "out", "node": "a"}, "when": null}],
            "name": "flow",
            "loops": [],
            "nodes": [{
                "view": null,
                "type": "agent",
                "name": "A",
                "id": "a",
                "inputs": [],
                "isolated_worktree": false,
                "outputs": [{"port_type": "markdown", "name": "out", "frontmatter": null},
                            {"port_type": "json", "name": "data"}],
                "env": {},
            }],
            "version": "1.0",
        });
        assert_eq!(
            file_yaml(&pipeline).unwrap(),
            "name: flow
version: '1.0'
nodes:
- id: a
  name: A
  type: agent
  isolated_worktree: false
  outputs:
  - name: out
  - name: data
    port_type: json
edges:
- source:
    node: a
    port: out
  target:
    node: b
    port: in
"
        );
    }
}
