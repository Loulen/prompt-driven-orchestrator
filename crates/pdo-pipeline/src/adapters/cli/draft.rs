//! `pdo pipeline draft`: the shared draft of a pipeline (ADR-0088), the one
//! the editor and every open canvas show, over `/pipelines/{id}/draft/content`.
//! A write lands live on the canvases, signed by the calling Acteur, and
//! freezes no version: a human saves the draft.

use anyhow::Result;
use clap::Subcommand;
use pdo_platform::adapters::cli::daemon::{print_json, read_text, segment, Daemon};
use serde_json::Value;

use super::body::{prompts_of, save_body};
use super::render::{answer, diagnose};

#[derive(Subcommand, Debug)]
pub enum DraftAction {
    /// Print the draft's YAML, unsaved changes included, then each node's
    /// prompt as YAML comments under a `# ==> prompt <node> <==` line: the
    /// output saves back as it is (`draft save` reads no prompt from it).
    /// `--json`: `{id, yaml, prompts}`.
    Show {
        id: String,
        #[arg(long)]
        json: bool,
    },
    /// Write the draft from a YAML file (`-` for the standard input), live on
    /// every open canvas. Records no version. A YAML that does not parse is
    /// refused with its reason, the draft unchanged; its warnings (an edge to
    /// a node it does not define, …) are printed on the error output.
    Save {
        id: String,
        file: String,
        /// A node's prompt, from a file (repeatable). The prompts not given
        /// are left as they are; a node the YAML does not define is refused.
        #[arg(long = "prompt", value_name = "NODE=FILE")]
        prompts: Vec<String>,
        #[arg(long)]
        json: bool,
    },
}

pub(super) fn run_draft(daemon: &Daemon, action: DraftAction) -> Result<()> {
    match action {
        DraftAction::Show { id, json } => {
            let draft = daemon
                .get(&format!("/pipelines/{}/draft/content", segment(&id)))?
                .ok()?
                .json()?;
            if json {
                print_json(&draft);
            } else {
                print!("{}", draft_text(&draft));
            }
        }
        DraftAction::Save {
            id,
            file,
            prompts,
            json,
        } => {
            let body = save_body(read_text(&file)?, &prompts_of(&prompts)?);
            let saved = daemon
                .put(&format!("/pipelines/{}/draft/content", segment(&id)), &body)?
                .ok()?
                .json()?;
            if !json {
                diagnose(&saved);
            }
            answer(&saved, json, |s| saved_line(s, &id));
        }
    }
    Ok(())
}

/// The YAML, then each prompt as comments under its `# ==> prompt <node> <==`
/// line: YAML still, that reads as the draft's own.
fn draft_text(draft: &Value) -> String {
    let mut text = draft["yaml"].as_str().unwrap_or_default().to_string();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    if let Some(prompts) = draft["prompts"].as_object() {
        for (node, prompt) in prompts {
            text.push_str(&format!("# ==> prompt {node} <==\n"));
            for line in prompt.as_str().unwrap_or_default().lines() {
                text.push_str(format!("# {line}").trim_end());
                text.push('\n');
            }
        }
    }
    text
}

/// `draft of <id> saved: <fields>`, or `unchanged` when it held all of it.
fn saved_line(saved: &Value, id: &str) -> String {
    let fields: Vec<&str> = saved["fields"]
        .as_array()
        .map(|f| f.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if fields.is_empty() {
        format!("draft of {id} unchanged")
    } else {
        format!("draft of {id} saved: {}", fields.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_draft_prints_its_yaml_then_each_prompt_as_comments() {
        let draft =
            json!({"yaml": "name: x", "prompts": {"a": "Do A.", "b": "Do B.\n\nThen C.\n"}});
        let text = draft_text(&draft);
        assert_eq!(
            text,
            "name: x\n# ==> prompt a <==\n# Do A.\n# ==> prompt b <==\n# Do B.\n#\n# Then C.\n"
        );
        let read: serde_yaml::Value = serde_yaml::from_str(&text).unwrap();
        assert_eq!(
            read,
            serde_yaml::from_str::<serde_yaml::Value>("name: x").unwrap()
        );
    }

    #[test]
    fn a_save_says_what_changed_or_that_nothing_did() {
        let changed = json!({"fields": ["name of worker", "prompt of worker"]});
        assert_eq!(
            saved_line(&changed, "solo"),
            "draft of solo saved: name of worker, prompt of worker"
        );
        assert_eq!(
            saved_line(&json!({"fields": []}), "solo"),
            "draft of solo unchanged"
        );
    }
}
