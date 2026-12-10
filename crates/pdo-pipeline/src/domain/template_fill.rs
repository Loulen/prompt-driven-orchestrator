//! The fill of a starter pipeline template (CONTEXT.md, *Pipelines de
//! démarrage*, *Trou (de modèle)*): a portable pipeline document whose prompts
//! and notes carry blanks written `{{name}}`, a name of lowercase letters and
//! underscores. The agent decides the values; this places them, exactly, and
//! refuses a template a blank would leave unfilled.
//!
//! A value may span several lines: its continuation lines take the
//! indentation of the line that holds the blank, so a value inside a YAML
//! block scalar stays inside it.

use std::collections::{BTreeMap, BTreeSet};

/// One template to fill: its file name and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub name: String,
    pub text: String,
}

/// Why a template cannot be filled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// Blanks the values do not define, sorted.
    Missing(Vec<String>),
    /// A `{{` is left after the fill (a value brought one, or a blank is
    /// misspelt: `{{Name}}`, `{{ name }}`).
    LeftOver,
}

/// A template refused, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateRefusal {
    pub template: String,
    pub refusal: Refusal,
}

impl std::fmt::Display for TemplateRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.refusal {
            Refusal::Missing(blanks) => {
                write!(f, "{}: no value for {}", self.template, blanks.join(", "))
            }
            Refusal::LeftOver => write!(f, "{}: a `{{{{` is left after filling", self.template),
        }
    }
}

/// The templates filled, in the order given, and the values no template uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filled {
    pub documents: Vec<Template>,
    pub unused: Vec<String>,
}

/// The blanks a text uses, sorted and once each.
pub fn blanks(text: &str) -> Vec<String> {
    let mut found = BTreeSet::new();
    let mut rest = text;
    while let Some((blank, after)) = next_blank(rest) {
        if let Some(name) = blank {
            found.insert(name.to_string());
        }
        rest = after;
    }
    found.into_iter().collect()
}

/// Every template filled with `values`, or every refusal: one template
/// refused fills none, so a caller writes all the documents or nothing.
pub fn fill_all(
    templates: &[Template],
    values: &BTreeMap<String, String>,
) -> Result<Filled, Vec<TemplateRefusal>> {
    let mut documents = Vec::new();
    let mut refusals = Vec::new();
    let mut used = BTreeSet::new();
    for template in templates {
        let needed = blanks(&template.text);
        used.extend(needed.iter().cloned());
        match fill(&template.text, values) {
            Ok(text) => documents.push(Template {
                name: template.name.clone(),
                text,
            }),
            Err(refusal) => refusals.push(TemplateRefusal {
                template: template.name.clone(),
                refusal,
            }),
        }
    }
    if !refusals.is_empty() {
        return Err(refusals);
    }
    let unused = values
        .keys()
        .filter(|name| !used.contains(*name))
        .cloned()
        .collect();
    Ok(Filled { documents, unused })
}

/// One text filled with `values`.
pub fn fill(text: &str, values: &BTreeMap<String, String>) -> Result<String, Refusal> {
    let missing: Vec<String> = blanks(text)
        .into_iter()
        .filter(|name| !values.contains_key(name))
        .collect();
    if !missing.is_empty() {
        return Err(Refusal::Missing(missing));
    }
    let filled: String = text
        .split_inclusive('\n')
        .map(|line| fill_line(line, values))
        .collect();
    if filled.contains("{{") {
        return Err(Refusal::LeftOver);
    }
    Ok(filled)
}

/// A line with its blanks replaced; a value's continuation lines take the
/// line's leading whitespace.
fn fill_line(line: &str, values: &BTreeMap<String, String>) -> String {
    let indent: String = line
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect();
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find("{{") {
        let (before, from) = rest.split_at(start);
        out.push_str(before);
        match next_blank(from) {
            Some((Some(name), after)) => {
                let value = values[name].trim_matches('\n');
                out.push_str(&value.replace('\n', &format!("\n{indent}")));
                rest = after;
            }
            // Not a blank: one brace on, so `{{{name}}}` still finds its
            // blank, as the beta kit's `fill.py` did.
            _ => {
                out.push('{');
                rest = &from[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The next `{{`, from the start of `text`: `Some(name)` and what follows the
/// blank when it is a blank, `None` and what follows its first brace when it
/// is not. `None` when no `{{` is left.
fn next_blank(text: &str) -> Option<(Option<&str>, &str)> {
    let start = text.find("{{")?;
    let from = &text[start + 2..];
    let len = from
        .bytes()
        .take_while(|b| b.is_ascii_lowercase() || *b == b'_')
        .count();
    if len > 0 && from[len..].starts_with("}}") {
        Some((Some(&from[..len]), &from[len + 2..]))
    } else {
        Some((None, &text[start + 1..]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn template(name: &str, text: &str) -> Template {
        Template {
            name: name.into(),
            text: text.into(),
        }
    }

    #[test]
    fn blanks_are_listed_sorted_and_once() {
        let text = "a {{version}} b {{git_flow}}\n{{version}} {{Name}} {{ spaced }} {{x1}}";
        assert_eq!(blanks(text), ["git_flow", "version"]);
    }

    #[test]
    fn a_blank_inside_extra_braces_is_found_and_filled() {
        assert_eq!(blanks("{{{a}}}"), ["a"]);
        assert_eq!(fill("{{{a}}}", &values(&[("a", "x")])), Ok("{x}".into()));
    }

    #[test]
    fn a_text_without_blank_has_none() {
        assert!(blanks("name: simple\n").is_empty());
    }

    #[test]
    fn blanks_are_replaced_in_place() {
        let filled = fill(
            "run: {{checks}} then {{version}}\n",
            &values(&[("checks", "make gate"), ("version", "none")]),
        );
        assert_eq!(filled.unwrap(), "run: make gate then none\n");
    }

    #[test]
    fn a_multiline_value_keeps_the_indentation_of_its_line() {
        let text = "nodes:\n  a:\n    prompt: |\n      Check:\n      {{checks}}\n    next: b\n";
        let filled = fill(text, &values(&[("checks", "- make fast\n- make scoped\n")])).unwrap();
        assert_eq!(
            filled,
            "nodes:\n  a:\n    prompt: |\n      Check:\n      - make fast\n      - make scoped\n    next: b\n"
        );
        let parsed: serde_yaml::Value = serde_yaml::from_str(&filled).unwrap();
        assert_eq!(
            parsed["nodes"]["a"]["prompt"].as_str(),
            Some("Check:\n- make fast\n- make scoped\n")
        );
    }

    #[test]
    fn a_missing_value_is_refused_and_named() {
        let refused = fill("{{a}} {{b}} {{c}}", &values(&[("b", "x")]));
        assert_eq!(refused, Err(Refusal::Missing(vec!["a".into(), "c".into()])));
    }

    #[test]
    fn a_double_brace_left_after_the_fill_is_refused() {
        assert_eq!(fill("{{Name}}", &values(&[])), Err(Refusal::LeftOver));
        assert_eq!(
            fill("{{a}}", &values(&[("a", "{{b}}")])),
            Err(Refusal::LeftOver)
        );
    }

    #[test]
    fn one_refused_template_fills_none() {
        let templates = [template("ok.yaml", "{{a}}"), template("ko.yaml", "{{b}}")];
        let refused = fill_all(&templates, &values(&[("a", "x")])).unwrap_err();
        assert_eq!(
            refused,
            [TemplateRefusal {
                template: "ko.yaml".into(),
                refusal: Refusal::Missing(vec!["b".into()]),
            }]
        );
        assert_eq!(refused[0].to_string(), "ko.yaml: no value for b");
    }

    #[test]
    fn an_unused_value_is_reported_not_refused() {
        let templates = [template("a.yaml", "{{a}}"), template("b.yaml", "plain")];
        let filled = fill_all(&templates, &values(&[("a", "x"), ("z", "y")])).unwrap();
        assert_eq!(filled.unused, ["z"]);
        assert_eq!(
            filled.documents,
            [template("a.yaml", "x"), template("b.yaml", "plain")]
        );
    }
}
