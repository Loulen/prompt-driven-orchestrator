use std::collections::HashMap;

use crate::domain::variable_resolver;

#[derive(Debug, Clone)]
pub struct EvalContext {
    pub iter: i64,
    pub fields: HashMap<String, serde_yaml::Value>,
    pub variables: HashMap<String, serde_yaml::Value>,
}

impl EvalContext {
    pub fn new(iter: i64) -> Self {
        Self {
            iter,
            fields: HashMap::new(),
            variables: HashMap::new(),
        }
    }

    pub fn with_variables(mut self, variables: HashMap<String, serde_yaml::Value>) -> Self {
        self.variables = variables;
        self
    }

    pub fn with_fields(mut self, fields: HashMap<String, serde_yaml::Value>) -> Self {
        self.fields = fields;
        self
    }
}

fn evaluate_predicate(
    predicate: &serde_yaml::Value,
    field_value: Option<&serde_yaml::Value>,
    variables: &HashMap<String, serde_yaml::Value>,
) -> bool {
    let Some(pred_map) = predicate.as_mapping() else {
        return false;
    };

    for (op_key, op_value) in pred_map {
        let Some(op) = op_key.as_str() else {
            return false;
        };

        let resolved = match variable_resolver::resolve_value(op_value, variables) {
            Ok(v) => v,
            Err(_) => return false,
        };

        if !apply_op(op, field_value, &resolved) {
            return false;
        }
    }

    true
}

fn apply_op(
    op: &str,
    field_value: Option<&serde_yaml::Value>,
    operand: &serde_yaml::Value,
) -> bool {
    match op {
        "eq" => val_eq(field_value, operand),
        "neq" => !val_eq(field_value, operand),
        "lt" => val_cmp(field_value, operand).is_some_and(|o| o.is_lt()),
        "lte" => val_cmp(field_value, operand).is_some_and(|o| o.is_le()),
        "gt" => val_cmp(field_value, operand).is_some_and(|o| o.is_gt()),
        "gte" => val_cmp(field_value, operand).is_some_and(|o| o.is_ge()),
        "in" => val_in(field_value, operand),
        "not_in" => !val_in(field_value, operand),
        _ => false,
    }
}

fn val_eq(field_value: Option<&serde_yaml::Value>, operand: &serde_yaml::Value) -> bool {
    let Some(fv) = field_value else {
        return false;
    };
    yaml_values_equal(fv, operand)
}

fn yaml_values_equal(a: &serde_yaml::Value, b: &serde_yaml::Value) -> bool {
    match (a, b) {
        (serde_yaml::Value::Number(na), serde_yaml::Value::Number(nb)) => {
            to_f64_num(na) == to_f64_num(nb)
        }
        (serde_yaml::Value::String(sa), serde_yaml::Value::String(sb)) => sa == sb,
        (serde_yaml::Value::Bool(ba), serde_yaml::Value::Bool(bb)) => ba == bb,
        (serde_yaml::Value::Null, serde_yaml::Value::Null) => true,
        _ => false,
    }
}

fn val_cmp(
    field_value: Option<&serde_yaml::Value>,
    operand: &serde_yaml::Value,
) -> Option<std::cmp::Ordering> {
    let fv = field_value?;
    match (fv, operand) {
        (serde_yaml::Value::Number(na), serde_yaml::Value::Number(nb)) => {
            to_f64_num(na).partial_cmp(&to_f64_num(nb))
        }
        (serde_yaml::Value::String(sa), serde_yaml::Value::String(sb)) => Some(sa.cmp(sb)),
        _ => None,
    }
}

fn val_in(field_value: Option<&serde_yaml::Value>, operand: &serde_yaml::Value) -> bool {
    let Some(fv) = field_value else {
        return false;
    };
    let Some(seq) = operand.as_sequence() else {
        return false;
    };
    seq.iter().any(|item| yaml_values_equal(fv, item))
}

fn to_f64_num(n: &serde_yaml::Number) -> f64 {
    if let Some(i) = n.as_i64() {
        i as f64
    } else if let Some(u) = n.as_u64() {
        u as f64
    } else {
        n.as_f64().unwrap_or(f64::NAN)
    }
}

pub fn evaluate_with_iter(when: &serde_yaml::Value, ctx: &EvalContext) -> bool {
    let Some(map) = when.as_mapping() else {
        return false;
    };

    for (key, predicate) in map {
        let Some(field_name) = key.as_str() else {
            return false;
        };

        if field_name == "any" {
            if !evaluate_any_with_iter(predicate, ctx) {
                return false;
            }
            continue;
        }

        if field_name == "iter" {
            let iter_val = serde_yaml::Value::Number(serde_yaml::Number::from(ctx.iter));
            if !evaluate_predicate(predicate, Some(&iter_val), &ctx.variables) {
                return false;
            }
            continue;
        }

        let field_value = ctx.fields.get(field_name);
        if !evaluate_predicate(predicate, field_value, &ctx.variables) {
            return false;
        }
    }

    true
}

fn evaluate_any_with_iter(clauses: &serde_yaml::Value, ctx: &EvalContext) -> bool {
    let Some(seq) = clauses.as_sequence() else {
        return false;
    };
    seq.iter().any(|clause| evaluate_with_iter(clause, ctx))
}

pub struct HaltContext {
    pub iter: i64,
    pub node_id: String,
    pub variables: HashMap<String, serde_yaml::Value>,
    pub fields: HashMap<String, serde_yaml::Value>,
}

pub fn render_halt_message(template: &str, ctx: &HaltContext) -> String {
    let mut result = template
        .replace("{iter}", &ctx.iter.to_string())
        .replace("{node-id}", &ctx.node_id);

    for (name, value) in &ctx.variables {
        let placeholder = format!("{{${name}}}");
        if result.contains(&placeholder) {
            let val_str = yaml_value_to_display_string(value);
            result = result.replace(&placeholder, &val_str);
        }
    }

    for (name, value) in &ctx.fields {
        if name == "iter" || name == "node-id" {
            continue;
        }
        let placeholder = format!("{{{name}}}");
        if result.contains(&placeholder) {
            let val_str = yaml_value_to_display_string(value);
            result = result.replace(&placeholder, &val_str);
        }
    }

    result
}

fn yaml_value_to_display_string(value: &serde_yaml::Value) -> String {
    match value {
        serde_yaml::Value::String(s) => s.clone(),
        serde_yaml::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(u) = n.as_u64() {
                u.to_string()
            } else {
                n.as_f64().unwrap_or(0.0).to_string()
            }
        }
        serde_yaml::Value::Bool(b) => b.to_string(),
        serde_yaml::Value::Null => "null".into(),
        other => serde_yaml::to_string(other)
            .unwrap_or_default()
            .trim()
            .to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn yaml<T: serde::de::DeserializeOwned>(text: &str) -> T {
        serde_yaml::from_str(text).unwrap_or_else(|e| panic!("{text}: {e}"))
    }

    /// The clause, the fields it reads, whether it holds, on lap 3 with `$max` at 5.
    #[test]
    fn whether_a_when_clause_holds() {
        let rows = [
            ("{}", "{}", true),
            ("iter: {eq: 3}", "{}", true),
            ("iter: {eq: 4}", "{}", false),
            ("iter: {neq: 3}", "{}", false),
            ("iter: {neq: 4}", "{}", true),
            ("iter: {lt: 4}", "{}", true),
            ("iter: {lt: 3}", "{}", false),
            ("iter: {lt: 2}", "{}", false),
            ("iter: {lte: 3}", "{}", true),
            ("iter: {lte: 2}", "{}", false),
            ("iter: {gt: 2}", "{}", true),
            ("iter: {gt: 3}", "{}", false),
            ("iter: {gt: 4}", "{}", false),
            ("iter: {gte: 3}", "{}", true),
            ("iter: {gte: 4}", "{}", false),
            ("iter: {in: [1, 3]}", "{}", true),
            ("iter: {in: [1, 2]}", "{}", false),
            ("iter: {not_in: [1, 2]}", "{}", true),
            ("iter: {not_in: [1, 3]}", "{}", false),
            // The lap is the Run's, whatever a file says.
            ("iter: {eq: 3}", "{iter: 9}", true),
            // Every operator of a field, every field of a clause.
            ("iter: {gte: 3, lte: 4}", "{}", true),
            ("iter: {gte: 2, lte: 2}", "{}", false),
            ("iter: {gte: 4, lte: 5}", "{}", false),
            ("{iter: {eq: 3}, v: {eq: a}}", "{v: a}", true),
            ("{iter: {eq: 3}, v: {eq: a}}", "{v: b}", false),
            ("{iter: {eq: 4}, v: {eq: a}}", "{v: a}", false),
            // `any` takes one clause, and stands beside the other fields.
            ("any: [{iter: {eq: 1}}, {v: {eq: a}}]", "{v: a}", true),
            ("any: [{iter: {eq: 3}}, {v: {eq: a}}]", "{v: b}", true),
            ("any: [{iter: {eq: 1}}, {v: {eq: a}}]", "{v: b}", false),
            ("{any: [{iter: {eq: 3}}], v: {eq: a}}", "{v: b}", false),
            ("any: []", "{}", false),
            // Values: a number is a number, text is ordered, nothing converts.
            ("v: {eq: 3}", "{v: 3.0}", true),
            ("v: {gt: 2}", "{v: 2.5}", true),
            (
                "v: {gt: 9223372036854775807}",
                "{v: 18446744073709551615}",
                true,
            ),
            ("v: {lt: 9}", "{v: .nan}", false),
            ("v: {lt: b}", "{v: a}", true),
            ("v: {lt: 5}", "{v: a}", false),
            ("v: {eq: 3}", "{v: '3'}", false),
            ("v: {eq: true}", "{v: true}", true),
            ("v: {eq: true}", "{v: false}", false),
            ("v: {eq: true}", "{v: 'true'}", false),
            ("v: {eq: null}", "{v: null}", true),
            ("v: {in: [a, b]}", "{v: b}", true),
            ("v: {in: [a, b]}", "{v: c}", false),
            // A field that is not there equals nothing.
            ("v: {eq: a}", "{}", false),
            ("v: {eq: null}", "{}", false),
            ("v: {neq: a}", "{}", true),
            ("v: {lt: 5}", "{}", false),
            ("v: {in: [a]}", "{}", false),
            ("v: {not_in: [a]}", "{}", true),
            // Variables, in a list too. One nobody defined makes the clause false.
            ("iter: {lt: $max}", "{}", true),
            ("iter: {gte: $max}", "{}", false),
            ("v: {in: [1, $max]}", "{v: 5}", true),
            ("iter: {neq: $nobody}", "{}", false),
            ("iter: {not_in: [1, $nobody]}", "{}", false),
            // What is not a clause is false.
            ("42", "{}", false),
            ("iter: 3", "{}", false),
            ("iter: {contains: 3}", "{}", false),
            ("iter: {3: 3}", "{}", false),
            ("3: {eq: 3}", "{}", false),
            ("any: {iter: {eq: 3}}", "{}", false),
            ("v: {in: a}", "{v: a}", false),
        ];
        let holds = |when: &str, fields: &str| {
            let ctx = EvalContext::new(3)
                .with_fields(yaml(fields))
                .with_variables(yaml("{max: 5}"));
            evaluate_with_iter(&yaml(when), &ctx)
        };
        let wrong = rows
            .iter()
            .filter(|(when, fields, yes)| holds(when, fields) != *yes);
        assert_eq!(wrong.collect::<Vec<_>>(), Vec::<&(&str, &str, bool)>::new());
    }

    #[test]
    fn the_message_of_an_end_edge() {
        let ctx = HaltContext {
            iter: 4,
            node_id: "review".into(),
            variables: yaml("{max: 5, who: QA}"),
            fields: yaml(
                "{iter: 9, node-id: x, verdict: FAIL, n: -2, big: 18446744073709551615, \
                 half: 0.5, ok: true, none: null, list: [a, b]}",
            ),
        };
        let message = |template| render_halt_message(template, &ctx);
        assert_eq!(message("Pipeline halted"), "Pipeline halted");
        assert_eq!(
            message(
                "{node-id} {iter}/{$max} for {$who}: {verdict} {verdict}, {nobody} {$nobody} {max}"
            ),
            "review 4/5 for QA: FAIL FAIL, {nobody} {$nobody} {max}"
        );
        assert_eq!(
            message("{n} {big} {half} {ok} {none} {list}"),
            "-2 18446744073709551615 0.5 true null - a\n- b"
        );
    }
}
