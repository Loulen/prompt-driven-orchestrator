//! `pdo support`: your Agent de support, the agent the core holds for you in
//! no Projet, with your rights. Open it on an agentic profile or a
//! harness, ask it, read it, close it; and the core's code it reads.

use std::path::Path;

use anyhow::Result;
use clap::Subcommand;
use pdo_platform::adapters::cli::daemon::{agent_choice, print_json, Daemon};
use serde_json::{json, Value};

use crate::domain::support_sources::core_source_dir;

#[derive(Subcommand, Debug)]
pub enum SupportAction {
    /// Open your support agent, on an agentic profile (`--profile`) or a
    /// harness (`--harness`, with `--model` and `--effort`), the question as
    /// its first message. Refused while one is open, unless `--replace`,
    /// which closes it first; refused with the reason when no machine can run
    /// it. It may still be starting on its Runner once this returns.
    Open {
        /// The question, as its first message; none opens it waiting for one.
        question: Option<String>,
        /// The id of an agentic profile (`pdo settings agent-profile list`).
        #[arg(long, conflicts_with = "harness")]
        profile: Option<String>,
        #[arg(long)]
        harness: Option<String>,
        #[arg(long, requires = "harness")]
        model: Option<String>,
        #[arg(long, requires = "harness")]
        effort: Option<String>,
        /// Close the support agent open now, if any, and open this one.
        #[arg(long)]
        replace: bool,
        #[arg(long)]
        json: bool,
    },
    /// Ask your open support agent a question: typed into its terminal and
    /// submitted once it reads its input (refused when it does not, a few
    /// seconds later). Set aside on its Runner, it resumes its conversation
    /// and reads the question first.
    Ask {
        question: String,
        #[arg(long)]
        json: bool,
    },
    /// Resume your support agent, set aside on its Runner after it was left
    /// idle: it goes on with its conversation, without a question.
    Resume {
        #[arg(long)]
        json: bool,
    },
    /// Your support agent: whether it lives, its agent, your last choice.
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Keep your support agent: answer « Still there? », its idle clock
    /// starts over.
    Keep {
        #[arg(long)]
        json: bool,
    },
    /// Close your support agent.
    Close {
        #[arg(long)]
        json: bool,
    },
    /// The folder of the core's code at this instance's tag: a shallow clone
    /// of the public repository, made the first time on the machine your
    /// support agent runs on, then reused. Refused, with nothing cloned, when
    /// this version has no public tag.
    Source {
        #[arg(long)]
        json: bool,
    },
}

/// Clones `repository` at a tag into a folder of this machine, or says why it
/// could not.
pub type CloneAt<'a> = &'a dyn Fn(&str, &str, &Path) -> Result<(), String>;

pub fn run_support(action: SupportAction, clone_at: CloneAt<'_>) -> Result<()> {
    let daemon = Daemon::from_env();
    match action {
        SupportAction::Open {
            question,
            profile,
            harness,
            model,
            effort,
            replace,
            json,
        } => {
            let Some(choice) = agent_choice(profile, harness, model, effort) else {
                anyhow::bail!("choose an agent: --profile <id>, or --harness <name>");
            };
            let mut body = json!({ "choice": choice, "replace": replace });
            if let Some(question) = question {
                body["question"] = question.into();
            }
            let status = daemon
                .post("/sessions/support", Some(&body))?
                .ok()?
                .json()?;
            report(&status, json, "opened");
        }
        SupportAction::Ask { question, json } => {
            let status = daemon
                .post(
                    "/sessions/support/ask",
                    Some(&json!({ "question": question })),
                )?
                .ok()?
                .json()?;
            report(&status, json, "asked");
        }
        SupportAction::Resume { json } => {
            let status = daemon
                .post("/sessions/support/resume", None)?
                .ok()?
                .json()?;
            report(&status, json, "resumed");
        }
        SupportAction::Status { json } => {
            let status = daemon.get("/sessions/support")?.ok()?.json()?;
            if json {
                print_json(&status);
            } else {
                println!("{}", status_line(&status));
            }
        }
        SupportAction::Keep { json } => {
            let status = daemon.post("/sessions/support/keep", None)?.ok()?.json()?;
            report(&status, json, "kept");
        }
        SupportAction::Close { json } => {
            let status = daemon.delete("/sessions/support", None)?.ok()?.json()?;
            report(&status, json, "closed");
        }
        SupportAction::Source { json } => {
            let source: Value = daemon
                .post("/sessions/support/source", Some(&json!({ "clones": true })))?
                .ok()?
                .json()?;
            let source = match source["repository"].as_str() {
                Some(repository) => cloned_here(repository, &source, clone_at)?,
                None => source,
            };
            if json {
                print_json(&source);
            } else {
                println!("{}", source["path"].as_str().unwrap_or_default());
            }
        }
    }
    Ok(())
}

/// The clone of `repository` at the tag `source` names, on this machine: the
/// one in the cache, else a new one. `source`, with its folder.
fn cloned_here(repository: &str, source: &Value, clone_at: CloneAt<'_>) -> Result<Value> {
    let tag = source["tag"].as_str().unwrap_or_default();
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .ok_or_else(|| anyhow::anyhow!("no home folder to clone the core's code into"))?;
    let dir = core_source_dir(&home.join(".pdo").join("core-source"), tag);
    if !dir.join(".git").exists() {
        clone_at(repository, tag, &dir)
            .map_err(|why| anyhow::anyhow!("the core's code at {tag} was not cloned: {why}"))?;
    }
    Ok(json!({ "tag": tag, "path": dir.display().to_string() }))
}

fn report(status: &Value, json: bool, done: &str) {
    if json {
        print_json(status);
    } else {
        println!("{done}: {}", status_line(status));
    }
}

/// One line: the session, whether it lives, and its agent.
fn status_line(status: &Value) -> String {
    let session = status["session"].as_str().unwrap_or("-");
    if status["alive"] != true {
        return format!("{session}\tclosed");
    }
    let phase = match status["phase"].as_str() {
        Some("preparing") => "preparing",
        Some("set_aside") if status["set_aside"]["resuming"] == true => "resuming",
        Some("set_aside") => "set aside",
        _ => "open",
    };
    let agent = &status["agent"];
    let combination: Vec<&str> = ["harness", "model", "effort"]
        .iter()
        .map(|k| agent[*k].as_str().unwrap_or("—"))
        .collect();
    format!(
        "{session}\t{phase}\t{}\t{}",
        agent["label"].as_str().unwrap_or("-"),
        combination.join(" · ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_says_the_session_and_its_agent() {
        let open = json!({
            "session": "pdo-support-operator",
            "alive": true,
            "agent": { "label": "Deep", "harness": "claude", "model": "opus", "effort": null },
        });
        assert_eq!(
            status_line(&open),
            "pdo-support-operator\topen\tDeep\tclaude · opus · —"
        );
        let mut aside = open.clone();
        aside["phase"] = json!("set_aside");
        aside["set_aside"] = json!({ "resuming": false });
        assert!(status_line(&aside).starts_with("pdo-support-operator\tset aside\t"));
        aside["set_aside"]["resuming"] = json!(true);
        assert!(status_line(&aside).starts_with("pdo-support-operator\tresuming\t"));
        let closed = json!({ "session": "pdo-support-operator", "alive": false, "agent": null });
        assert_eq!(status_line(&closed), "pdo-support-operator\tclosed");
    }
}
