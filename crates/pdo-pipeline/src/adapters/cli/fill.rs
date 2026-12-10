//! `pdo pipeline fill`: the blanks of starter pipeline templates, or the
//! templates filled from a values file. Local and pure (no daemon, no route):
//! ADR-0097 asks a command of every route, not a route of every command, as
//! for `pdo migrate` or `pdo docs`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use pdo_platform::adapters::cli::daemon::{print_json, read_json_file, read_text};
use serde_json::{json, Value};

use crate::domain::template_fill::{blanks, fill_all, not_blanks, Template};

/// `--list`: each template's blanks, one line per template; a `{{` that is
/// no blank, which the fill would refuse, is a warning naming its line.
pub(super) fn list(paths: &[String], json: bool) -> Result<()> {
    let templates = read_templates(paths)?;
    if json {
        let listed: Vec<Value> = templates
            .iter()
            .zip(paths)
            .map(|(t, path)| {
                let not_blanks: Vec<Value> = not_blanks(&t.text)
                    .into_iter()
                    .map(|left| json!({ "line": left.line, "fragment": left.fragment }))
                    .collect();
                json!({
                    "template": t.name,
                    "path": path,
                    "blanks": blanks(&t.text),
                    "not_blanks": not_blanks,
                })
            })
            .collect();
        print_json(&Value::Array(listed));
    } else {
        for template in &templates {
            println!("{}: {}", template.name, blanks(&template.text).join(", "));
        }
        for template in &templates {
            for left in not_blanks(&template.text) {
                eprintln!(
                    "warning: {}: {left} is no blank, the fill will refuse it",
                    template.name
                );
            }
        }
    }
    Ok(())
}

/// `--values --out`: every template filled into `out`, under its file name,
/// or nothing written at all when one blank would stay empty.
pub(super) fn fill(paths: &[String], values: &str, out: &str, json: bool) -> Result<()> {
    let templates = read_templates(paths)?;
    let values = values_of(&read_json_file(values)?)?;
    let filled = fill_all(&templates, &values).map_err(|refusals| {
        let lines: Vec<String> = refusals.iter().map(ToString::to_string).collect();
        anyhow::anyhow!("nothing written:\n{}", lines.join("\n"))
    })?;
    let out = Path::new(out);
    // Checked before the first write, so a target that cannot be written
    // leaves `out` as it was too.
    for document in &filled.documents {
        let target = out.join(&document.name);
        if target.exists() && !target.is_file() {
            bail!("nothing written: {} is not a file", target.display());
        }
    }
    std::fs::create_dir_all(out).with_context(|| format!("cannot create {}", out.display()))?;
    let mut written = Vec::new();
    for document in &filled.documents {
        let target = out.join(&document.name);
        std::fs::write(&target, &document.text)
            .with_context(|| format!("cannot write {}", target.display()))?;
        written.push((document.name.as_str(), target));
    }
    if json {
        print_json(&report(&written, &filled.unused));
    } else {
        for (name, target) in &written {
            println!("{name} -> {}", target.display());
        }
        if !filled.unused.is_empty() {
            eprintln!("warning: unused values: {}", filled.unused.join(", "));
        }
    }
    Ok(())
}

fn report(written: &[(&str, PathBuf)], unused: &[String]) -> Value {
    json!({
        "written": written
            .iter()
            .map(|(name, target)| json!({ "template": name, "path": target.display().to_string() }))
            .collect::<Vec<_>>(),
        "unused": unused,
    })
}

/// The templates, named after their file; two of the same file name would
/// write over each other in `--out`, refused.
fn read_templates(paths: &[String]) -> Result<Vec<Template>> {
    let mut names = BTreeSet::new();
    paths
        .iter()
        .map(|path| {
            let name = Path::new(path)
                .file_name()
                .and_then(|n| n.to_str())
                .with_context(|| format!("{path} names no file"))?
                .to_string();
            if !names.insert(name.clone()) {
                bail!("two templates are named {name}: their filled documents would collide");
            }
            Ok(Template {
                name,
                text: read_text(path)?,
            })
        })
        .collect()
}

/// The values file: a JSON object, blank name -> text (a number or a boolean
/// is written as it reads).
fn values_of(file: &Value) -> Result<BTreeMap<String, String>> {
    let Some(object) = file.as_object() else {
        bail!("the values file is not a JSON object (blank name -> value)");
    };
    object
        .iter()
        .map(|(name, value)| {
            let text = match value {
                Value::String(text) => text.clone(),
                Value::Number(_) | Value::Bool(_) => value.to_string(),
                _ => bail!("the value of {name} is not a text, a number or a boolean"),
            };
            Ok((name.clone(), text))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::portable::interpret;
    use crate::domain::template_fill::fill as fill_text;

    #[test]
    fn values_are_texts_numbers_or_booleans() {
        let values = values_of(&json!({ "a": "x", "n": 2, "b": true })).unwrap();
        assert_eq!(values["a"], "x");
        assert_eq!(values["n"], "2");
        assert_eq!(values["b"], "true");
        assert!(values_of(&json!({ "a": ["x"] })).is_err());
        assert!(values_of(&json!(["x"])).is_err());
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pdo-fill-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(dir: &Path, name: &str, text: &str) -> String {
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        path.display().to_string()
    }

    #[test]
    fn a_refused_fill_writes_nothing_and_creates_no_directory() {
        let dir = scratch("refused");
        let ok = write(&dir, "ok.yaml", "{{a}}");
        let ko = write(&dir, "ko.yaml", "{{b}}");
        let values = write(&dir, "values.json", r#"{"a": "x"}"#);
        let out = dir.join("out");
        let err = fill(&[ok, ko], &values, &out.display().to_string(), false).unwrap_err();
        assert!(err.to_string().contains("ko.yaml: no value for b"), "{err}");
        assert!(!out.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_fill_writes_each_template_under_its_name() {
        let dir = scratch("written");
        let a = write(&dir, "a.yaml", "x: {{a}}\n");
        let values = write(&dir, "values.json", r#"{"a": "1", "spare": "y"}"#);
        let out = dir.join("out");
        fill(&[a], &values, &out.display().to_string(), true).unwrap();
        assert_eq!(
            std::fs::read_to_string(out.join("a.yaml")).unwrap(),
            "x: 1\n"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn two_templates_of_the_same_file_name_are_refused() {
        let dir = scratch("same-name");
        std::fs::create_dir_all(dir.join("b")).unwrap();
        let first = write(&dir, "a.yaml", "x");
        let second = write(&dir.join("b"), "a.yaml", "y");
        assert!(read_templates(&[first, second]).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_target_that_is_not_a_file_writes_nothing() {
        let dir = scratch("not-a-file");
        let a = write(&dir, "a.yaml", "x");
        let b = write(&dir, "b.yaml", "y");
        let values = write(&dir, "values.json", "{}");
        let out = dir.join("out");
        std::fs::create_dir_all(out.join("b.yaml")).unwrap();
        assert!(fill(&[a, b], &values, &out.display().to_string(), false).is_err());
        assert!(!out.join("a.yaml").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The beta kit's templates, mirroring what `fill.py` did on them: filled
    /// with sample multi-line values, each reads as a portable document whose
    /// prompts carry no `{{`.
    #[test]
    fn the_beta_templates_fill_into_documents_the_import_reads() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scripts/starter-pipelines/skill/pdo-starter-pipelines/templates");
        // The kit moving (CORE-520) moves this path with it.
        let entries = std::fs::read_dir(&dir).expect("the beta kit's templates");
        let mut seen = 0;
        for entry in entries {
            let path = entry.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(not_blanks(&text).is_empty(), "{}", path.display());
            let sample: BTreeMap<String, String> = blanks(&text)
                .into_iter()
                .map(|n| (n.clone(), format!("sample {n}\nsecond line of {n}")))
                .collect();
            let filled = fill_text(&text, &sample).unwrap();
            let document = interpret(&filled).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            for (node, prompt) in &document.prompts {
                assert!(!prompt.contains("{{"), "{}: {node}", path.display());
            }
            // A multi-line value stays whole inside its prompt: its second
            // line kept the indentation of its blank's line, inside the block
            // scalar (deeper when the blank sits in an indented list item).
            for name in sample.keys() {
                for prompt in document.prompts.values() {
                    if prompt.contains(&format!("sample {name}")) {
                        let lines: Vec<&str> = prompt.lines().map(str::trim_start).collect();
                        assert!(
                            lines.join("\n").contains(&sample[name]),
                            "{}: {name}",
                            path.display()
                        );
                    }
                }
            }
            seen += 1;
        }
        assert_eq!(seen, 5);
    }
}
