//! `pdo pipeline template`: the Modèle d'interface of an interactive node and
//! its Consigne du modèle (« Template usage prompt » in the editor). A write
//! uploads the file to `/pipelines/{id}/templates`, then saves the pipeline
//! with the node's `interface_template` changed, as its next version.

use anyhow::{bail, Context, Result};
use clap::Subcommand;
use pdo_platform::adapters::cli::daemon::{
    print_json, read_file_bytes, read_text, segment, Daemon,
};
use serde_json::Value;
use serde_yaml::{Mapping, Value as Yaml};

use super::body::save_body;
use super::render::{answer, diagnose};

const FIELD: &str = "interface_template";

#[derive(Subcommand, Debug)]
pub enum TemplateAction {
    /// Print a node's Modèle d'interface (file, size, SHA-256) and its
    /// Consigne du modèle. `--output` writes the file itself, as uploaded
    /// (`-` for the standard output).
    Show {
        id: String,
        node: String,
        #[arg(long, short, value_name = "FILE")]
        output: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Attach an HTML file (at most 1 MiB) to an interactive node as its
    /// Modèle d'interface, saved as the pipeline's next version. It replaces
    /// the one there; the Consigne du modèle stays.
    Set {
        id: String,
        node: String,
        file: String,
        #[arg(long)]
        json: bool,
    },
    /// Remove a node's Modèle d'interface, its Consigne du modèle with it.
    Remove {
        id: String,
        node: String,
        #[arg(long)]
        json: bool,
    },
    /// Write a node's Consigne du modèle, added under its prompt at launch:
    /// TEXT, or `--file` (`-` for the standard input). `--clear` empties it.
    Prompt {
        id: String,
        node: String,
        #[arg(conflicts_with_all = ["file", "clear"])]
        text: Option<String>,
        #[arg(long, value_name = "FILE", conflicts_with = "clear")]
        file: Option<String>,
        #[arg(long)]
        clear: bool,
        #[arg(long)]
        json: bool,
    },
}

pub(super) fn run_template(daemon: &Daemon, action: TemplateAction) -> Result<()> {
    match action {
        TemplateAction::Show {
            id,
            node,
            output,
            json,
        } => {
            let yaml = saved_yaml(daemon, &id)?;
            let Some(template) = template_of(&yaml, &node)? else {
                bail!("node '{node}' of {id} has no interface template");
            };
            if let Some(path) = output {
                let sha256 = template["sha256"].as_str().unwrap_or_default();
                let bytes = daemon.get_bytes(&format!(
                    "/pipelines/{}/templates/{}",
                    segment(&id),
                    segment(sha256)
                ))?;
                write_output(&path, &bytes)?;
            } else if json {
                print_json(&template);
            } else {
                print!("{}", template_text(&template));
            }
        }
        TemplateAction::Set {
            id,
            node,
            file,
            json,
        } => {
            let yaml = saved_yaml(daemon, &id)?;
            interactive_node(&yaml, &node)?;
            let bytes = read_file_bytes(&file)?;
            let name = std::path::Path::new(&file)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let uploaded = daemon
                .post_bytes(
                    &format!(
                        "/pipelines/{}/templates?file={}",
                        segment(&id),
                        segment(&name)
                    ),
                    "text/html",
                    bytes,
                )?
                .ok()?
                .json()?;
            let changed = change_template(&yaml, &node, |kept| {
                let mut field = uploaded.clone();
                if let Some(prompt) = kept.and_then(|k| k["prompt"].as_str().map(str::to_string)) {
                    field["prompt"] = Value::String(prompt);
                }
                Ok(Some(field))
            })?;
            save_changed(
                daemon,
                &id,
                changed,
                json,
                &format!("template of {node} set"),
            )?;
        }
        TemplateAction::Remove { id, node, json } => {
            let yaml = saved_yaml(daemon, &id)?;
            let changed = change_template(&yaml, &node, |kept| match kept {
                Some(_) => Ok(None),
                None => bail!("node '{node}' has no interface template"),
            })?;
            let line = format!("template of {node} removed");
            save_changed(daemon, &id, changed, json, &line)?;
        }
        TemplateAction::Prompt {
            id,
            node,
            text,
            file,
            clear,
            json,
        } => {
            let prompt = match (text, file, clear) {
                (_, _, true) => String::new(),
                (Some(text), _, _) => text,
                (None, Some(file), _) => read_text(&file)?,
                (None, None, false) => bail!("give the prompt as TEXT or --file, or --clear"),
            };
            let yaml = saved_yaml(daemon, &id)?;
            let changed = change_template(&yaml, &node, |kept| {
                let Some(mut field) = kept else {
                    bail!("node '{node}' has no interface template: set one first");
                };
                match prompt.trim().is_empty() {
                    true => field.as_object_mut().map(|f| f.remove("prompt")),
                    false => field
                        .as_object_mut()
                        .map(|f| f.insert("prompt".into(), Value::String(prompt.clone()))),
                };
                Ok(Some(field))
            })?;
            let line = match clear || prompt.trim().is_empty() {
                true => format!("template usage prompt of {node} cleared"),
                false => format!("template usage prompt of {node} written"),
            };
            save_changed(daemon, &id, changed, json, &line)?;
        }
    }
    Ok(())
}

/// The YAML of the pipeline's last version.
fn saved_yaml(daemon: &Daemon, id: &str) -> Result<String> {
    let detail = daemon
        .get(&format!("/pipelines/{}", segment(id)))?
        .ok()?
        .json()?;
    Ok(detail["yaml"].as_str().unwrap_or_default().to_string())
}

/// Save `yaml` as the next version, its prompts left as they are.
fn save_changed(daemon: &Daemon, id: &str, yaml: String, json: bool, line: &str) -> Result<()> {
    let saved = daemon
        .put(
            &format!("/pipelines/{}", segment(id)),
            &save_body(yaml, &Default::default()),
        )?
        .ok()?
        .json()?;
    if !json {
        diagnose(&saved);
    }
    answer(&saved, json, |_| format!("{id}: {line}"));
    Ok(())
}

fn write_output(path: &str, bytes: &[u8]) -> Result<()> {
    if path == "-" {
        std::io::Write::write_all(&mut std::io::stdout(), bytes).context("cannot write")?;
        return Ok(());
    }
    std::fs::write(path, bytes).with_context(|| format!("cannot write {path}"))?;
    eprintln!("template written to {path}");
    Ok(())
}

/// `file  size bytes  sha256`, then the Consigne du modèle when it has one.
fn template_text(template: &Value) -> String {
    let mut text = format!(
        "{}\t{} bytes\tsha256 {}\n",
        template["file"].as_str().unwrap_or_default(),
        template["size"].as_u64().unwrap_or_default(),
        template["sha256"].as_str().unwrap_or_default(),
    );
    if let Some(prompt) = template["prompt"].as_str().filter(|p| !p.trim().is_empty()) {
        text.push_str("Template usage prompt:\n");
        text.push_str(prompt);
        if !prompt.ends_with('\n') {
            text.push('\n');
        }
    }
    text
}

fn parse(yaml: &str) -> Result<Yaml> {
    serde_yaml::from_str(yaml).context("the pipeline's YAML does not parse")
}

fn node_of<'a>(doc: &'a Yaml, node: &str) -> Result<&'a Mapping> {
    doc.get("nodes")
        .and_then(Yaml::as_sequence)
        .into_iter()
        .flatten()
        .filter_map(Yaml::as_mapping)
        .find(|n| n.get("id").and_then(Yaml::as_str) == Some(node))
        .with_context(|| format!("no node '{node}' in the pipeline"))
}

/// The node's `interface_template`, as JSON; `None` when it has none.
fn template_of(yaml: &str, node: &str) -> Result<Option<Value>> {
    let doc = parse(yaml)?;
    node_of(&doc, node)?
        .get(FIELD)
        .map(|field| serde_json::to_value(field).context("unreadable interface_template"))
        .transpose()
}

/// Refused unless `node` is an interactive agent node: a template is its
/// alone.
fn interactive_node(yaml: &str, node: &str) -> Result<()> {
    let doc = parse(yaml)?;
    let found = node_of(&doc, node)?;
    let kind = found.get("type").and_then(Yaml::as_str).unwrap_or("agent");
    if kind != "agent" {
        bail!("node '{node}' is a {kind} node: a template belongs to an interactive agent node");
    }
    if found.get("interactive").and_then(Yaml::as_bool) != Some(true) {
        bail!("node '{node}' is not interactive: turn Interactive on first");
    }
    Ok(())
}

/// `yaml` with the node's `interface_template` as `change` makes it from the
/// one it has (`None`: removed).
fn change_template(
    yaml: &str,
    node: &str,
    change: impl FnOnce(Option<Value>) -> Result<Option<Value>>,
) -> Result<String> {
    let kept = template_of(yaml, node)?;
    let next = change(kept)?;
    let mut doc = parse(yaml)?;
    let found = doc
        .get_mut("nodes")
        .and_then(Yaml::as_sequence_mut)
        .into_iter()
        .flatten()
        .filter_map(Yaml::as_mapping_mut)
        .find(|n| n.get("id").and_then(Yaml::as_str) == Some(node))
        .with_context(|| format!("no node '{node}' in the pipeline"))?;
    match next {
        Some(field) => {
            found.insert(FIELD.into(), serde_yaml::to_value(field)?);
        }
        None => {
            found.remove(FIELD);
        }
    }
    serde_yaml::to_string(&doc).context("cannot write the pipeline's YAML")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const YAML: &str = "name: x\nnodes:\n  - id: grill\n    name: Grill\n    type: agent\n    interactive: true\n  - id: run\n    name: Run\n    type: script\n  - id: quiet\n    name: Quiet\n    type: agent\n";

    #[test]
    fn a_template_lands_on_its_node_and_the_prompt_beside_it() {
        let field = json!({"file": "g.html", "sha256": "a".repeat(64), "size": 12});
        let set = change_template(YAML, "grill", |_| Ok(Some(field.clone()))).unwrap();
        assert_eq!(template_of(&set, "grill").unwrap(), Some(field));
        let prompted = change_template(&set, "grill", |kept| {
            let mut f = kept.unwrap();
            f["prompt"] = json!("Fill it.");
            Ok(Some(f))
        })
        .unwrap();
        let read = template_of(&prompted, "grill").unwrap().unwrap();
        assert_eq!(read["prompt"], "Fill it.");
        assert!(template_text(&read).ends_with("Template usage prompt:\nFill it.\n"));
        let removed = change_template(&prompted, "grill", |_| Ok(None)).unwrap();
        assert_eq!(template_of(&removed, "grill").unwrap(), None);
        assert_eq!(template_of(&removed, "run").unwrap(), None);
    }

    #[test]
    fn only_an_interactive_agent_node_takes_a_template() {
        assert!(interactive_node(YAML, "grill").is_ok());
        let script = interactive_node(YAML, "run").unwrap_err().to_string();
        assert!(script.contains("is a script node"), "{script}");
        let quiet = interactive_node(YAML, "quiet").unwrap_err().to_string();
        assert!(quiet.contains("not interactive"), "{quiet}");
        let missing = interactive_node(YAML, "nope").unwrap_err().to_string();
        assert!(missing.contains("no node 'nope'"), "{missing}");
    }
}
