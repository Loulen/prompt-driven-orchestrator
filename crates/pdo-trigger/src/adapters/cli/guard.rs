//! `pdo trigger test-guard`: a guard's dry run, over `POST /triggers/guard/test`.

use anyhow::Result;
use clap::Args;
use pdo_platform::adapters::cli::daemon::{absolute_path, print_json, Daemon};
use serde_json::json;

use super::render::guard_text;

#[derive(Args, Debug)]
pub struct GuardTry {
    /// The guard command (`sh -c`); exit 0 fires, anything else skips.
    #[arg(long)]
    guard: String,
    /// The repository it runs in.
    #[arg(long)]
    repo: Option<String>,
    /// The Project of its Trigger, which says who may try a guard.
    #[arg(long)]
    project: Option<String>,
    #[arg(long)]
    json: bool,
}

pub(super) fn try_guard(daemon: &Daemon, asked: GuardTry) -> Result<()> {
    let repo = asked.repo.as_deref().map(absolute_path).transpose()?;
    let result = daemon
        .post(
            "/triggers/guard/test",
            Some(&json!({
                "guard_command": asked.guard,
                "target_repo": repo,
                "project_id": asked.project,
            })),
        )?
        .ok()?
        .json()?;
    if asked.json {
        print_json(&result);
    } else {
        print!("{}", guard_text(&result));
    }
    Ok(())
}
