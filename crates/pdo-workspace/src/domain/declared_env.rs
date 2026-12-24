//! The **variables d'environnement déclarées** (CONTEXT.md, ADR draft « les
//! variables d'environnement déclarées »): name = value pairs posed in the
//! environment of a Run's sessions, on four layers — instance < Projet < Run <
//! Node — merged **by name** at each session's launch, the most specific
//! winning. A value may cite tokens PDO replaces at that launch. The names the
//! core sets itself are refused at every write, and a value marked secret is
//! never read back.
//!
//! Pure rules: the names, the merge, the tokens, the masking. The layers are
//! stored by the workspace (instance, Projet, Run) and the pipeline (Node).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// One declared variable as a layer stores it and the API carries it.
///
/// On a read, a secret's `value` is `null`: it is never read back. On a write,
/// a secret sent with a `null` value keeps the value stored under its name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DeclaredVar {
    pub name: String,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub secret: bool,
}

impl DeclaredVar {
    /// A plain (non-secret) variable.
    pub fn plain(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: Some(value.into()),
            secret: false,
        }
    }

    /// A secret variable.
    pub fn secret(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            secret: true,
            ..Self::plain(name, value)
        }
    }
}

/// Who a stored layer belongs to: the instance, a Projet or a Run. The Node
/// layer lives in the pipeline, never in this store.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum EnvOwner {
    Instance,
    Project(String),
    Run(String),
}

impl EnvOwner {
    /// The `(scope, scope id)` the layer is stored under.
    pub fn key(&self) -> (&'static str, &str) {
        match self {
            Self::Instance => ("instance", "instance"),
            Self::Project(id) => ("project", id),
            Self::Run(id) => ("run", id),
        }
    }
}

/// The layer a variable comes from, coarsest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum EnvLayer {
    Instance,
    Project,
    Run,
    Node,
}

/// A variable as a session receives it: its value with the tokens replaced
/// (`None` once masked), and the layer that won.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ResolvedVar {
    pub name: String,
    pub value: Option<String>,
    pub layer: EnvLayer,
    pub secret: bool,
}

/// The names the core sets in every session, refused at every layer: a silent
/// redefinition of `PDO_RUN_ID` would break the completion.
pub const RESERVED_NAMES: &[&str] = &["PATH", "HOME"];
/// The prefix of the core's own variables, refused like [`RESERVED_NAMES`].
pub const RESERVED_PREFIX: &str = "PDO_";

/// The tokens a value may cite, replaced at each session's launch.
pub const TOKENS: &[&str] = &["run_id", "node_id", "iter", "run_dir", "worktree", "repo"];

/// Why `name` cannot be declared, or `None` when it can: a shell identifier
/// the core does not set itself.
pub fn name_refusal(name: &str) -> Option<String> {
    refusal(name, "it cannot be declared")
}

/// Why `name` cannot name a **Secret confié** (CONTEXT.md), or `None` when it
/// can: the variable that carries it follows the rule of the declared ones.
pub fn secret_name_refusal(name: &str) -> Option<String> {
    refusal(name, "it cannot name a secret")
}

/// The rule of both; `reserved` ends the refusal of a name the core sets.
fn refusal(name: &str, reserved: &str) -> Option<String> {
    let mut chars = name.chars();
    let valid = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !valid {
        return Some(format!(
            "`{name}` is not a valid variable name (letters, digits and _, not starting with a digit)"
        ));
    }
    if RESERVED_NAMES.contains(&name) || name.starts_with(RESERVED_PREFIX) {
        return Some(format!(
            "`{name}` is reserved by PDO (PATH, HOME, PDO_*): {reserved}"
        ));
    }
    None
}

/// Check a layer before it is written: every name declarable, each once.
/// The first refusal names its variable.
pub fn validate<'a>(names: impl IntoIterator<Item = &'a str>) -> Result<(), String> {
    let mut seen = std::collections::BTreeSet::new();
    for name in names {
        if let Some(refusal) = name_refusal(name) {
            return Err(refusal);
        }
        if !seen.insert(name) {
            return Err(format!("`{name}` is declared twice"));
        }
    }
    Ok(())
}

/// The layer `next` as it is stored, given the one stored before: names
/// checked ([`validate`]), each secret sent without a value keeping the value
/// stored under its name, a plain variable without a value being empty.
pub fn to_store(
    next: Vec<DeclaredVar>,
    stored: &[DeclaredVar],
) -> Result<Vec<DeclaredVar>, String> {
    let next: Vec<DeclaredVar> = next
        .into_iter()
        .map(|var| DeclaredVar {
            name: var.name.trim().to_string(),
            ..var
        })
        .collect();
    validate(next.iter().map(|var| var.name.as_str()))?;
    next.into_iter()
        .map(|mut var| {
            if var.value.is_none() {
                if var.secret {
                    let kept = stored
                        .iter()
                        .find(|old| old.name == var.name)
                        .and_then(|old| old.value.clone());
                    match kept {
                        Some(value) => var.value = Some(value),
                        None => return Err(format!("the secret `{}` needs a value", var.name)),
                    }
                } else {
                    var.value = Some(String::new());
                }
            }
            Ok(var)
        })
        .collect()
}

/// `vars` as they are read back: each secret without its value.
pub fn masked(vars: &[DeclaredVar]) -> Vec<DeclaredVar> {
    vars.iter()
        .map(|var| DeclaredVar {
            value: if var.secret { None } else { var.value.clone() },
            ..var.clone()
        })
        .collect()
}

/// The values the tokens stand for, at one session's launch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tokens {
    pub run_id: String,
    pub node_id: String,
    pub iter: i64,
    pub run_dir: String,
    pub worktree: String,
    pub repo: String,
}

impl Tokens {
    /// `value` with each `{token}` replaced; an unknown `{…}` is left as is.
    pub fn substitute(&self, value: &str) -> String {
        let iter = self.iter.to_string();
        let mut out = String::with_capacity(value.len());
        let mut rest = value;
        while let Some(start) = rest.find('{') {
            out.push_str(&rest[..start]);
            let after = &rest[start + 1..];
            let replaced = after.find('}').and_then(|end| {
                let token = match &after[..end] {
                    "run_id" => self.run_id.as_str(),
                    "node_id" => self.node_id.as_str(),
                    "iter" => iter.as_str(),
                    "run_dir" => self.run_dir.as_str(),
                    "worktree" => self.worktree.as_str(),
                    "repo" => self.repo.as_str(),
                    _ => return None,
                };
                Some((token, end))
            });
            match replaced {
                Some((token, end)) => {
                    out.push_str(token);
                    rest = &after[end + 1..];
                }
                None => {
                    out.push('{');
                    rest = after;
                }
            }
        }
        out.push_str(rest);
        out
    }
}

/// The layers merged **by name**, the later layer winning, each value with its
/// tokens replaced; in name order. A name the core reserves is dropped, should
/// a layer written before the rule still carry one.
pub fn resolve(layers: &[(EnvLayer, &[DeclaredVar])], tokens: &Tokens) -> Vec<ResolvedVar> {
    let mut merged: BTreeMap<&str, (EnvLayer, &DeclaredVar)> = BTreeMap::new();
    for (layer, vars) in layers {
        for var in *vars {
            if name_refusal(&var.name).is_none() {
                merged.insert(var.name.as_str(), (*layer, var));
            }
        }
    }
    merged
        .into_values()
        .map(|(layer, var)| ResolvedVar {
            name: var.name.clone(),
            value: Some(tokens.substitute(var.value.as_deref().unwrap_or_default())),
            layer,
            secret: var.secret,
        })
        .collect()
}

/// `resolved` as the event log and the API keep it: each secret without its
/// value.
pub fn masked_resolved(resolved: &[ResolvedVar]) -> Vec<ResolvedVar> {
    resolved
        .iter()
        .map(|var| ResolvedVar {
            value: if var.secret { None } else { var.value.clone() },
            ..var.clone()
        })
        .collect()
}

/// A Node's layer as the pipeline YAML writes it (`env:` mapping of a node),
/// in name order. Never secret: the pipeline is plain text.
pub fn node_layer(env: &BTreeMap<String, String>) -> Vec<DeclaredVar> {
    env.iter()
        .map(|(name, value)| DeclaredVar::plain(name, value))
        .collect()
}

/// Parse a `NAME=VALUE` pair (the CLI's `--env`). The value may hold `=`.
pub fn parse_assignment(raw: &str) -> Result<DeclaredVar, String> {
    let (name, value) = raw
        .split_once('=')
        .ok_or_else(|| format!("`{raw}` is not NAME=VALUE"))?;
    let name = name.trim();
    if let Some(refusal) = name_refusal(name) {
        return Err(refusal);
    }
    Ok(DeclaredVar::plain(name, value))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens() -> Tokens {
        Tokens {
            run_id: "r1".into(),
            node_id: "build".into(),
            iter: 2,
            run_dir: "/repo/.pdo/runs/r1".into(),
            worktree: "/repo/.pdo/runs/r1/worktree".into(),
            repo: "/repo".into(),
        }
    }

    fn value_of<'a>(resolved: &'a [ResolvedVar], name: &str) -> (Option<&'a str>, EnvLayer) {
        let var = resolved.iter().find(|v| v.name == name).unwrap();
        (var.value.as_deref(), var.layer)
    }

    #[test]
    fn the_project_beats_the_instance_and_the_instance_fills_the_gap() {
        let instance = [
            DeclaredVar::plain("FOO", "a"),
            DeclaredVar::plain("BAR", "x"),
        ];
        let project = [DeclaredVar::plain("FOO", "b")];
        let resolved = resolve(
            &[
                (EnvLayer::Instance, &instance),
                (EnvLayer::Project, &project),
            ],
            &tokens(),
        );
        assert_eq!(value_of(&resolved, "FOO"), (Some("b"), EnvLayer::Project));
        assert_eq!(value_of(&resolved, "BAR"), (Some("x"), EnvLayer::Instance));
        let resolved = resolve(&[(EnvLayer::Instance, &instance)], &tokens());
        assert_eq!(value_of(&resolved, "FOO"), (Some("a"), EnvLayer::Instance));
    }

    #[test]
    fn the_run_and_the_node_win_name_by_name() {
        let instance = [DeclaredVar::plain("A", "i"), DeclaredVar::plain("B", "i")];
        let project = [DeclaredVar::plain("B", "p"), DeclaredVar::plain("C", "p")];
        let run = [DeclaredVar::plain("C", "r"), DeclaredVar::plain("D", "r")];
        let node = [DeclaredVar::plain("D", "n")];
        let resolved = resolve(
            &[
                (EnvLayer::Instance, &instance),
                (EnvLayer::Project, &project),
                (EnvLayer::Run, &run),
                (EnvLayer::Node, &node),
            ],
            &tokens(),
        );
        let names: Vec<_> = resolved.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["A", "B", "C", "D"]);
        assert_eq!(value_of(&resolved, "A"), (Some("i"), EnvLayer::Instance));
        assert_eq!(value_of(&resolved, "B"), (Some("p"), EnvLayer::Project));
        assert_eq!(value_of(&resolved, "C"), (Some("r"), EnvLayer::Run));
        assert_eq!(value_of(&resolved, "D"), (Some("n"), EnvLayer::Node));
    }

    #[test]
    fn every_token_is_replaced_and_an_unknown_one_is_kept() {
        let t = tokens();
        assert_eq!(
            t.substitute("{run_dir}/target"),
            "/repo/.pdo/runs/r1/target"
        );
        assert_eq!(t.substitute("{run_id}-{node_id}-{iter}"), "r1-build-2");
        assert_eq!(
            t.substitute("{worktree}|{repo}"),
            "/repo/.pdo/runs/r1/worktree|/repo"
        );
        assert_eq!(t.substitute("{home} {run_id"), "{home} {run_id");
        assert_eq!(t.substitute("plain"), "plain");
        assert_eq!(t.substitute("{{run_id}}"), "{r1}");
    }

    #[test]
    fn the_tokens_are_replaced_in_the_resolved_values() {
        let project = [DeclaredVar::plain("CARGO_TARGET_DIR", "{run_dir}/target")];
        let resolved = resolve(&[(EnvLayer::Project, &project)], &tokens());
        assert_eq!(
            resolved[0].value.as_deref(),
            Some("/repo/.pdo/runs/r1/target")
        );
    }

    #[test]
    fn a_secret_is_refused_the_same_names_as_a_secret() {
        assert_eq!(
            secret_name_refusal("PATH").unwrap(),
            "`PATH` is reserved by PDO (PATH, HOME, PDO_*): it cannot name a secret"
        );
        assert!(secret_name_refusal("A-B").unwrap().contains("not a valid"));
        assert_eq!(secret_name_refusal("DEMO"), None);
    }

    #[test]
    fn the_reserved_names_are_refused() {
        for name in ["PATH", "HOME", "PDO_RUN_ID", "PDO_NODE_ID", "PDO_ANYTHING"] {
            assert!(name_refusal(name).unwrap().contains("reserved"), "{name}");
        }
        for name in ["", "1A", "A-B", "A B"] {
            assert!(
                name_refusal(name).unwrap().contains("not a valid"),
                "{name}"
            );
        }
        for name in ["FOO", "_X", "CARGO_TARGET_DIR", "PDOX", "pdo_lower"] {
            assert_eq!(name_refusal(name), None, "{name}");
        }
    }

    #[test]
    fn a_layer_with_a_reserved_or_twice_declared_name_is_refused() {
        assert!(validate(["FOO", "PDO_RUN_ID"])
            .unwrap_err()
            .contains("PDO_RUN_ID"));
        assert!(validate(["FOO", "FOO"]).unwrap_err().contains("twice"));
        assert!(validate(["FOO", "BAR"]).is_ok());
    }

    #[test]
    fn a_secret_sent_without_value_keeps_the_stored_one() {
        let stored = [DeclaredVar::secret("TOKEN", "s3cr3t")];
        let next = vec![
            DeclaredVar {
                name: " TOKEN ".into(),
                value: None,
                secret: true,
            },
            DeclaredVar {
                name: "EMPTY".into(),
                value: None,
                secret: false,
            },
        ];
        let stored = to_store(next, &stored).unwrap();
        assert_eq!(stored[0], DeclaredVar::secret("TOKEN", "s3cr3t"));
        assert_eq!(stored[1], DeclaredVar::plain("EMPTY", ""));
        let unknown = vec![DeclaredVar {
            name: "NEW".into(),
            value: None,
            secret: true,
        }];
        assert!(to_store(unknown, &[]).unwrap_err().contains("NEW"));
        assert!(to_store(vec![DeclaredVar::plain("HOME", "/x")], &[]).is_err());
    }

    #[test]
    fn a_secret_is_masked_on_read_but_resolved_for_the_session() {
        let project = [
            DeclaredVar::secret("TOKEN", "s3cr3t"),
            DeclaredVar::plain("A", "1"),
        ];
        assert_eq!(masked(&project)[0].value, None);
        assert_eq!(masked(&project)[1].value.as_deref(), Some("1"));
        let resolved = resolve(&[(EnvLayer::Project, &project)], &tokens());
        assert_eq!(value_of(&resolved, "TOKEN").0, Some("s3cr3t"));
        let shown = masked_resolved(&resolved);
        assert_eq!(value_of(&shown, "TOKEN").0, None);
        assert_eq!(value_of(&shown, "A").0, Some("1"));
    }

    #[test]
    fn a_reserved_name_stored_before_the_rule_never_reaches_a_session() {
        let instance = [
            DeclaredVar::plain("PDO_RUN_ID", "x"),
            DeclaredVar::plain("OK", "1"),
        ];
        let resolved = resolve(&[(EnvLayer::Instance, &instance)], &tokens());
        assert_eq!(resolved.len(), 1);
        assert_eq!(resolved[0].name, "OK");
    }

    #[test]
    fn the_cli_assignment_keeps_the_equal_signs_of_its_value() {
        assert_eq!(
            parse_assignment("GREETING=a=b").unwrap(),
            DeclaredVar::plain("GREETING", "a=b")
        );
        assert!(parse_assignment("NOVALUE").is_err());
        assert!(parse_assignment("PDO_NODE_ID=x")
            .unwrap_err()
            .contains("reserved"));
    }
}
