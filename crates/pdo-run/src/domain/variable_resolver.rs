use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct ResolveError {
    pub variable_name: String,
}

impl std::fmt::Display for ResolveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "undefined variable: ${}", self.variable_name)
    }
}

#[allow(dead_code)]
pub fn resolve_variables(
    pipeline_defaults: &HashMap<String, serde_yaml::Value>,
    run_overrides: &HashMap<String, serde_yaml::Value>,
) -> HashMap<String, serde_yaml::Value> {
    let mut resolved = pipeline_defaults.clone();
    for (k, v) in run_overrides {
        resolved.insert(k.clone(), v.clone());
    }
    resolved
}

pub fn resolve_value(
    operand: &serde_yaml::Value,
    resolved_vars: &HashMap<String, serde_yaml::Value>,
) -> Result<serde_yaml::Value, ResolveError> {
    if let Some(s) = operand.as_str() {
        if let Some(var_name) = s.strip_prefix('$') {
            return resolved_vars.get(var_name).cloned().ok_or(ResolveError {
                variable_name: var_name.to_string(),
            });
        }
    }
    if let Some(seq) = operand.as_sequence() {
        let resolved_seq: Result<Vec<serde_yaml::Value>, ResolveError> = seq
            .iter()
            .map(|item| resolve_value(item, resolved_vars))
            .collect();
        return Ok(serde_yaml::Value::Sequence(resolved_seq?));
    }
    Ok(operand.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    /// `$name` is the variable, anywhere in a list; everything else stays as it is.
    #[test]
    fn what_an_operand_becomes() {
        let vars = serde_yaml::from_str("{max: 5, mode: strict, list: [1, $max]}").unwrap();
        let becomes = |operand: &str| {
            let operand = serde_yaml::from_str(operand).unwrap();
            match resolve_value(&operand, &vars) {
                Ok(value) => serde_json::to_string(&value).unwrap(),
                Err(error) => error.to_string(),
            }
        };
        let rows = [
            ("$max", "5"),
            ("$mode", r#""strict""#),
            ("max", r#""max""#),
            ("a$max", r#""a$max""#),
            ("42", "42"),
            ("0.5", "0.5"),
            ("true", "true"),
            ("[1, $max, [$mode]]", r#"[1,5,["strict"]]"#),
            ("$list", r#"[1,"$max"]"#), // the value of a variable is not read again
            ("$nobody", "undefined variable: $nobody"),
            ("[1, $nobody]", "undefined variable: $nobody"),
        ];
        for (operand, value) in rows {
            assert_eq!(becomes(operand), value, "{operand}");
        }
    }
}
