use std::collections::HashMap;

use crate::domain::condition;
use pdo_pipeline::domain::pipeline::{NodeDef, NodeType};

pub fn route<'a>(
    switch: &'a NodeDef,
    frontmatter: &HashMap<String, serde_yaml::Value>,
    vars: &HashMap<String, serde_yaml::Value>,
    iter: i64,
) -> &'a str {
    assert_eq!(switch.node_type, NodeType::Switch);

    let ctx = condition::EvalContext::new(iter)
        .with_fields(frontmatter.clone())
        .with_variables(vars.clone());

    for port in &switch.outputs {
        if port.name == "default" {
            continue;
        }
        if let Some(when) = &port.when {
            if condition::evaluate_with_iter(when, &ctx) {
                return &port.name;
            }
        }
    }

    "default"
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    /// The first port whose clause holds, else `default`. `condition.rs` has the clauses.
    #[test]
    fn the_port_a_switch_takes() {
        let switch: NodeDef = serde_yaml::from_str(
            r#"
id: sw
name: sw
type: switch
inputs: [{ name: in }]
outputs:
  - { name: default, when: { iter: { gte: 1 } } }
  - { name: unguarded }
  - { name: pass, when: { verdict: { eq: PASS }, score: { gte: "$bar" } } }
  - { name: late, when: { iter: { gt: 2 } } }
  - { name: again, when: { verdict: { in: [PASS, RETRY] } } }
"#,
        )
        .unwrap();
        let vars = HashMap::from([("bar".to_string(), 7.into())]);
        let port = |fields, iter| {
            route(&switch, &serde_yaml::from_str(fields).unwrap(), &vars, iter).to_string()
        };
        assert_eq!(port("{verdict: PASS, score: 7}", 3), "pass");
        assert_eq!(port("{verdict: PASS, score: 6}", 3), "late");
        assert_eq!(port("{verdict: PASS, score: 6}", 2), "again");
        assert_eq!(port("{verdict: FAIL}", 2), "default");
        assert_eq!(port("{}", 1), "default");
    }
}
