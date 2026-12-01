//! The Verdict de passage (MT-19, amendment of ADR-0081): the frontmatter key
//! `scenario_verdict` the core reserves. A tester node declares it on an
//! output, `enum[pass, fail]` and nothing else; at the node's completion PDO
//! records the value in the Run's log (`scenario_verdict_recorded`). For the
//! routing and the output check it stays an ordinary enum field.

use super::definition::PipelineDef;
use super::diagnostic::ParseError;
use super::node::{FrontmatterFieldDecl, Port, PortType};

/// The reserved frontmatter key.
pub const SCENARIO_VERDICT: &str = "scenario_verdict";

/// The only values it takes, in the order it is declared: `pass`, `fail`.
pub const SCENARIO_VERDICT_VALUES: [&str; 2] = ["pass", "fail"];

/// Whether `decl` is the one declaration of the key PDO admits: an `enum`
/// whose values are exactly `pass` and `fail`, in any order.
fn admitted(decl: &FrontmatterFieldDecl) -> bool {
    let Some(allowed) = decl.allowed.as_ref() else {
        return false;
    };
    decl.field_type == "enum"
        && allowed.len() == SCENARIO_VERDICT_VALUES.len()
        && SCENARIO_VERDICT_VALUES
            .iter()
            .all(|value| allowed.iter().any(|a| a == value))
}

/// How a refused declaration reads in the refusal: `type: enum, allowed:
/// [pass, fail, maybe]`.
fn described(decl: &FrontmatterFieldDecl) -> String {
    match &decl.allowed {
        Some(allowed) => format!(
            "type: {}, allowed: [{}]",
            decl.field_type,
            allowed.join(", ")
        ),
        None => format!("type: {}", decl.field_type),
    }
}

/// Refuses a Pipeline that declares `scenario_verdict` as anything but
/// `enum[pass, fail]`, on a port (input or output) or a live artifact: a typo
/// would otherwise leave its Runs silently without a verdict. The refusal
/// names the key, the node and the port.
pub(crate) fn reserved_scenario_verdict(pipeline: &PipelineDef) -> Result<(), ParseError> {
    for node in &pipeline.nodes {
        let schemas = node
            .inputs
            .iter()
            .chain(&node.outputs)
            .map(|port| (&port.name, &port.frontmatter))
            .chain(
                node.live_artifacts
                    .iter()
                    .map(|live| (&live.name, &live.frontmatter)),
            );
        for (owner, schema) in schemas {
            let Some(decl) = schema.as_ref().and_then(|s| s.get(SCENARIO_VERDICT)) else {
                continue;
            };
            if !admitted(decl) {
                return Err(ParseError::InvalidField(format!(
                    "node '{}': '{owner}' declares the reserved frontmatter key \
                     '{SCENARIO_VERDICT}' as `{}`; PDO reserves it for the Verdict de \
                     passage, declare it `type: enum, allowed: [pass, fail]` or rename \
                     the field",
                    node.id,
                    described(decl)
                )));
            }
        }
    }
    Ok(())
}

/// Whether the output `port` declares the Verdict de passage: a markdown
/// port (the only one with a frontmatter) whose schema names the key. The
/// rule of the preamble and of the recording at the completion.
pub fn declares_scenario_verdict(port: &Port) -> bool {
    port.port_type == PortType::Markdown
        && port
            .frontmatter
            .as_ref()
            .is_some_and(|schema| schema.contains_key(SCENARIO_VERDICT))
}

/// The Verdict de passage a frontmatter value reads as: `pass` or `fail`,
/// `None` for any other value (absent, another word, another type).
pub fn scenario_verdict_of(value: &serde_yaml::Value) -> Option<&'static str> {
    let value = value.as_str()?;
    SCENARIO_VERDICT_VALUES
        .iter()
        .copied()
        .find(|verdict| *verdict == value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::pipeline::parse_pipeline;

    fn tester(declaration: &str) -> String {
        format!(
            "name: t\nversion: \"1.0\"\nnodes:\n  - id: start\n    name: Start\n    type: start\n    outputs:\n      - name: user_prompt\n  - id: tester\n    name: Tester\n    type: agent\n    outputs:\n      - name: report\n        frontmatter:\n          scenario_verdict: {declaration}\n  - id: end\n    name: End\n    type: end\n    inputs:\n      - name: result\nedges: []\n"
        )
    }

    #[test]
    fn the_enum_pass_fail_is_admitted_in_either_order() {
        for declaration in [
            "{ type: enum, allowed: [pass, fail] }",
            "{ type: enum, allowed: [fail, pass] }",
        ] {
            assert!(
                parse_pipeline(&tester(declaration)).is_ok(),
                "{declaration}"
            );
        }
    }

    #[test]
    fn any_other_declaration_is_refused_naming_the_key() {
        for declaration in [
            "{ type: enum, allowed: [pass, fail, maybe] }",
            "{ type: enum, allowed: [pass] }",
            "{ type: enum, allowed: [Pass, Fail] }",
            "{ type: enum, allowed: [pass, pass] }",
            "{ type: enum }",
            "{ type: string }",
            "{ type: bool }",
        ] {
            let refusal = parse_pipeline(&tester(declaration))
                .err()
                .unwrap_or_else(|| panic!("{declaration} was admitted"))
                .to_string();
            assert!(refusal.contains("'scenario_verdict'"), "{refusal}");
            assert!(refusal.contains("node 'tester'"), "{refusal}");
            assert!(refusal.contains("'report'"), "{refusal}");
        }
    }

    #[test]
    fn the_refusal_says_what_was_declared() {
        let refusal = parse_pipeline(&tester("{ type: enum, allowed: [pass, fail, maybe] }"))
            .err()
            .unwrap()
            .to_string();
        assert!(
            refusal.contains("`type: enum, allowed: [pass, fail, maybe]`"),
            "{refusal}"
        );
    }

    #[test]
    fn a_live_artifact_declaring_the_key_otherwise_is_refused_too() {
        let yaml = tester("{ type: enum, allowed: [pass, fail] }").replace(
            "    outputs:\n      - name: report\n",
            "    live_artifacts:\n      - name: progress\n        frontmatter:\n          scenario_verdict: { type: string }\n    outputs:\n      - name: report\n",
        );
        let refusal = parse_pipeline(&yaml).err().unwrap().to_string();
        assert!(refusal.contains("'progress'"), "{refusal}");
    }

    #[test]
    fn a_value_reads_as_a_verdict_only_when_it_is_pass_or_fail() {
        let read = |raw: &str| scenario_verdict_of(&serde_yaml::from_str(raw).unwrap());
        assert_eq!(read("pass"), Some("pass"));
        assert_eq!(read("fail"), Some("fail"));
        for other in ["maybe", "PASS", "true", "1", "~"] {
            assert_eq!(read(other), None, "{other}");
        }
    }
}
