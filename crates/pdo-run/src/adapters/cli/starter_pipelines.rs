//! `pdo starter-pipelines setup <project> [--source-branch <branch>]`
//! (CORE-521): a thin client of `POST /starter-pipelines/setup`. The setup
//! pipeline, the rights and the Run stay behind the route; the command prints
//! the Run d'initialisation's id and its link.

use anyhow::{Context, Result};
use clap::Subcommand;
use pdo_extension_api::run_link;
use pdo_platform::adapters::cli::daemon::{print_json, Daemon};
use serde_json::{json, Value};

#[derive(Subcommand, Debug)]
pub enum StarterPipelinesAction {
    /// Start the Run d'initialisation of a Project: its agent reads the
    /// repository, fills the five starter pipelines with you, imports and
    /// validates them. Imports the setup pipeline first when the registry
    /// has none; an edited one is used as it is.
    Setup {
        /// The Project's id (`pdo project list`): the Run works in its
        /// primary repository.
        project: String,
        /// The branch the Run starts from; the Project's default otherwise.
        #[arg(long)]
        source_branch: Option<String>,
        /// Print the daemon's answer as JSON.
        #[arg(long)]
        json: bool,
    },
}

pub fn run_starter_pipelines(action: StarterPipelinesAction) -> Result<()> {
    let daemon = Daemon::from_env();
    match action {
        StarterPipelinesAction::Setup {
            project,
            source_branch,
            json,
        } => {
            let body = json!({ "project_id": project, "source_branch": source_branch });
            let created = daemon
                .post("/starter-pipelines/setup", Some(&body))?
                .ok()?
                .json()?;
            if json {
                print_json(&created);
            } else {
                let base = pdo_kernel::public_url::env_public_url()
                    .unwrap_or_else(|| daemon.url().to_string());
                println!("{}", created_text(&created, &base)?);
            }
        }
    }
    Ok(())
}

/// `Run <id> created: <link>`, the link under `base` (the Public URL, else
/// the daemon's address).
fn created_text(created: &Value, base: &str) -> Result<String> {
    let run_id = created["run_id"]
        .as_str()
        .with_context(|| format!("`run_id` missing from the daemon's answer: {created}"))?;
    Ok(format!(
        "Run {run_id} created: {}/{}",
        base.trim_end_matches('/'),
        run_link(run_id)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_created_run_is_printed_with_its_link_under_the_base() {
        let created = json!({ "run_id": "20261210-1-abc" });
        assert_eq!(
            created_text(&created, "https://pdo.example.net/").unwrap(),
            "Run 20261210-1-abc created: https://pdo.example.net/#/runs/20261210-1-abc"
        );
        assert!(created_text(&json!({}), "http://localhost:3000").is_err());
    }
}
