//! The Node layer of the declared variables (CORE-382): a node's `env` key in
//! the pipeline YAML, a mapping `NAME: value`. Like `provisioning`, it stays
//! in the document rather than in [`super::NodeDef`]: the run context reads it
//! from the pipeline it launches, the editor receives it beside the node.

use std::collections::BTreeMap;

use pdo_workspace::domain::declared_env;

/// The `env` a node of the YAML declares, in name order; empty when it has
/// none. Refused when it is no mapping of scalars, or names a variable the
/// core reserves (`PATH`, `HOME`, `PDO_*`).
pub fn node_env(raw_node: &serde_yaml::Value) -> Result<BTreeMap<String, String>, String> {
    let node_id = raw_node
        .get("id")
        .and_then(serde_yaml::Value::as_str)
        .unwrap_or("?");
    let Some(raw) = raw_node.get("env").filter(|v| !v.is_null()) else {
        return Ok(BTreeMap::new());
    };
    let mapping = raw
        .as_mapping()
        .ok_or_else(|| format!("node '{node_id}': `env` must map each name to its value"))?;
    let mut env = BTreeMap::new();
    for (name, value) in mapping {
        let name = name
            .as_str()
            .ok_or_else(|| format!("node '{node_id}': an `env` name must be text"))?;
        let value = match value {
            serde_yaml::Value::String(s) => s.clone(),
            serde_yaml::Value::Number(n) => n.to_string(),
            serde_yaml::Value::Bool(b) => b.to_string(),
            serde_yaml::Value::Null => String::new(),
            _ => {
                return Err(format!(
                    "node '{node_id}': the value of `{name}` must be text"
                ))
            }
        };
        env.insert(name.to_string(), value);
    }
    declared_env::validate(env.keys().map(String::as_str))
        .map_err(|refusal| format!("node '{node_id}': {refusal}"))?;
    Ok(env)
}

/// The `env` of the node `node_id` in the pipeline `yaml`; empty when the node
/// or its `env` is absent, or the document does not parse.
pub fn node_env_in(yaml: &str, node_id: &str) -> BTreeMap<String, String> {
    let Ok(document) = serde_yaml::from_str::<serde_yaml::Value>(yaml) else {
        return BTreeMap::new();
    };
    document
        .get("nodes")
        .and_then(serde_yaml::Value::as_sequence)
        .and_then(|nodes| {
            nodes
                .iter()
                .find(|node| node.get("id").and_then(serde_yaml::Value::as_str) == Some(node_id))
        })
        .and_then(|node| node_env(node).ok())
        .unwrap_or_default()
}

/// The first refusal among the nodes of a document, if any.
pub(super) fn refusal(raw: &serde_yaml::Value) -> Option<String> {
    raw.get("nodes")
        .and_then(serde_yaml::Value::as_sequence)?
        .iter()
        .find_map(|node| node_env(node).err())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(yaml: &str) -> serde_yaml::Value {
        serde_yaml::from_str(yaml).unwrap()
    }

    #[test]
    fn a_node_env_reads_its_scalars_as_text() {
        let env = node_env(&node(
            "id: a\nenv:\n  GREETING: hello\n  PORT: 8080\n  ON: true\n",
        ))
        .unwrap();
        assert_eq!(env["GREETING"], "hello");
        assert_eq!(env["PORT"], "8080");
        assert_eq!(env["ON"], "true");
        assert!(node_env(&node("id: a\n")).unwrap().is_empty());
    }

    #[test]
    fn a_reserved_name_or_a_nested_value_is_refused_naming_the_node() {
        let err = node_env(&node("id: a\nenv:\n  PDO_RUN_ID: x\n")).unwrap_err();
        assert!(
            err.contains("node 'a'") && err.contains("PDO_RUN_ID"),
            "{err}"
        );
        assert!(node_env(&node("id: a\nenv:\n  X: [1]\n")).is_err());
        assert!(node_env(&node("id: a\nenv: [X]\n")).is_err());
    }

    #[test]
    fn the_env_of_one_node_is_found_in_its_document() {
        let yaml = "nodes:\n  - id: a\n    env:\n      X: '1'\n  - id: b\n";
        assert_eq!(node_env_in(yaml, "a")["X"], "1");
        assert!(node_env_in(yaml, "b").is_empty());
        assert!(node_env_in(yaml, "zz").is_empty());
    }
}
