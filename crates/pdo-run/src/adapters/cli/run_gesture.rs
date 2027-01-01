//! `pdo run show|cancel|pause|resume|retry|reopen|archive|retry-teardown|purge-caches|…`:
//! the gestures of the Runs list and of the run view, over `/runs/{id}*`
//! (what a Run shows: [`super::run_read`]). A thin client of the shared one
//! (`pdo_platform::adapters::cli::daemon`): who may, which state allows what,
//! stay behind the route; a refusal prints the daemon's sentence.

use anyhow::Result;
use clap::{Subcommand, ValueEnum};
use pdo_platform::adapters::cli::daemon::{print_json, read_text, segment, Daemon};
use serde_json::json;

pub(super) use super::run_answer::{command, said, shown, value};
use super::run_pipeline_cli::{run_run_pipeline, RunPipelineAction};
use super::run_render::{cost_cap, effect, node_lines, purged_line, resumed_line, waits, CostCap};
use super::run_repos::edit_repos;

/// The gestures on one Run, and what it shows. Exits **4** when the daemon
/// knows no such Run.
#[derive(Subcommand, Debug)]
pub enum RunGesture {
    /// The Run in a line (id, status, pipeline, name), then its nodes, one
    /// tab-separated line each: id, status, iteration.
    Show {
        run_id: String,
        #[arg(long)]
        json: bool,
    },
    /// Give up on a live Run: no node is launched any more, every running
    /// node is stopped, the Run ends `halted` (« cancelled »). It can then be
    /// retried (`pdo run retry`) or reopened (`pdo run reopen`).
    Cancel {
        run_id: String,
        #[arg(long)]
        json: bool,
    },
    /// Pause a running Run: nothing new is launched until `pdo run resume`.
    Pause {
        run_id: String,
        #[arg(long)]
        json: bool,
    },
    /// Resume a paused, halted or failed Run; a Run set aside resumes its
    /// sessions, on a provided Runner that carries it.
    Resume {
        run_id: String,
        #[arg(long)]
        json: bool,
    },
    /// Set a Run aside: its sessions stop, its place on its Runner is given
    /// back; its nodes still wait for you. An answer or `pdo run resume`
    /// resumes it. A node at work refuses, or is waited for `--turn-delay`.
    SetAside {
        run_id: String,
        /// Seconds a node at work may take to end its turn.
        #[arg(long)]
        turn_delay: Option<u64>,
        #[arg(long)]
        json: bool,
    },
    /// Retry a finished Run whole: it is archived and a new Run starts with the
    /// same pipeline, input and repositories. Prints the new Run. Refused as
    /// the archive is, while the Run holds work archiving would lose.
    Retry {
        run_id: String,
        /// Archive the Run even when its work is not retained: it is lost.
        #[arg(long)]
        force: bool,
        #[arg(long)]
        json: bool,
    },
    /// Reopen a finished Run, or one parked by an incident (a dead session):
    /// what was done stays done, the rest runs again.
    Reopen {
        run_id: String,
        #[arg(long)]
        json: bool,
    },
    /// Archive a Run and its finished child Runs: their worktrees go, their
    /// history stays. Refused while one of them holds work archiving would
    /// lose (commits no other branch holds, uncommitted files), listed.
    Archive {
        run_id: String,
        /// Archive even work that is not retained: it is lost.
        #[arg(long)]
        force: bool,
        /// Print the verdict, archive nothing; may refresh the remote-tracking
        /// refs, as the archive does before it refuses.
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        json: bool,
    },
    /// Remove again what the teardown of an archived Run left on the disk (an
    /// incomplete archive), once its cause is fixed; queued, not awaited.
    RetryTeardown {
        run_id: String,
        #[arg(long)]
        json: bool,
    },
    /// Purge the build caches of a Run that is not running (every directory
    /// tagged `CACHEDIR.TAG`): its worktrees, branch and outputs stay.
    PurgeCaches {
        run_id: String,
        #[arg(long)]
        json: bool,
    },
    /// Forget an archived Run: it leaves the list for good.
    Forget {
        run_id: String,
        #[arg(long)]
        json: bool,
    },
    /// Rename a Run; an empty name clears it.
    Rename {
        run_id: String,
        name: String,
        #[arg(long)]
        json: bool,
    },
    /// Add or remove secondary repositories of a running Run.
    Repos {
        run_id: String,
        /// A repository to add (path or URL), repeatable.
        #[arg(long)]
        add: Vec<String>,
        /// The repositories added by `--add` are read-only.
        #[arg(long, requires = "add")]
        read_only: bool,
        /// A secondary repository to remove, repeatable.
        #[arg(long)]
        remove: Vec<String>,
        #[arg(long)]
        json: bool,
    },
    /// Write an artifact into the Run's blackboard (a path under its artifacts).
    Inject {
        run_id: String,
        path: String,
        #[arg(long, conflicts_with = "file", required_unless_present = "file")]
        content: Option<String>,
        /// Read the content from a file, `-` for the standard input.
        #[arg(long)]
        file: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Leave a node or a loop region through `--to`, past its conditions. `--to`
    /// still waits for the branches at work that lead to it, named in the answer.
    /// Refused once a node `--to` leads to has run without it.
    ForceRoute {
        run_id: String,
        #[arg(long)]
        from: String,
        #[arg(long)]
        to: String,
        #[arg(long)]
        json: bool,
    },
    /// End a loop region, run it N more laps (`--bump`), set its lap cap
    /// (`--max`) or its cost cap in dollars (`--max-cost`, `none` removes it).
    Region {
        run_id: String,
        region_id: String,
        #[arg(
            long,
            conflicts_with_all = ["bump", "max", "max_cost"],
            required_unless_present_any = ["bump", "max", "max_cost"]
        )]
        end: bool,
        #[arg(long, conflicts_with_all = ["max", "max_cost"])]
        bump: Option<i64>,
        #[arg(long, conflicts_with = "max_cost")]
        max: Option<i64>,
        /// The loop's cost cap in dollars, `none` to remove it. Applies live:
        /// under what the loop already spent, it stops at its next re-entry.
        #[arg(long, value_name = "USD|none", value_parser = cost_cap)]
        max_cost: Option<CostCap>,
        #[arg(long)]
        json: bool,
    },
    /// Start or stop the Run's Pipeline Manager.
    Manager {
        #[arg(value_enum)]
        switch: Switch,
        run_id: String,
        #[arg(long)]
        json: bool,
    },
    /// The Run's own pipeline: show, export, save, overwrite the shared one.
    Pipeline {
        #[command(subcommand)]
        action: RunPipelineAction,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Switch {
    Start,
    Stop,
}

pub fn run_run_gesture(gesture: RunGesture) -> Result<()> {
    let daemon = Daemon::from_env();
    match gesture {
        RunGesture::Show { run_id, json } => {
            let run = daemon
                .get(&format!("/runs/{}", segment(&run_id)))?
                .ok()?
                .json()?;
            if json {
                print_json(&run);
            } else {
                print!("{}", node_lines(&run));
            }
        }
        RunGesture::Cancel { run_id, json } => {
            let answer = command(&daemon, &run_id, json!({ "kind": "cancel_run" }))?;
            said(&answer, json, &format!("{run_id} cancelled"));
        }
        RunGesture::Pause { run_id, json } => {
            let answer = command(&daemon, &run_id, json!({ "kind": "pause_run" }))?;
            said(&answer, json, &format!("{run_id} paused"));
        }
        RunGesture::Resume { run_id, json } => {
            let answer = command(&daemon, &run_id, json!({ "kind": "resume_run" }))?;
            said(&answer, json, &resumed_line(&run_id, &answer));
        }
        RunGesture::SetAside {
            run_id,
            turn_delay,
            json,
        } => {
            let body = json!({ "turn_delay_secs": turn_delay });
            let path = format!("/runs/{}/set-aside", segment(&run_id));
            let answer = value(daemon.post(&path, Some(&body))?)?;
            said(&answer, json, &format!("{run_id} set aside"));
        }
        RunGesture::Retry {
            run_id,
            force,
            json,
        } => {
            let body = json!({ "kind": "retry_all", "force": force });
            let answer = command(&daemon, &run_id, body)?;
            let new = answer["run_id"].as_str().unwrap_or_default();
            said(&answer, json, &format!("{run_id} retried as {new}"));
        }
        RunGesture::Reopen { run_id, json } => {
            let answer = command(&daemon, &run_id, json!({ "kind": "reopen_run" }))?;
            said(
                &answer,
                json,
                &format!("{run_id} reopened{}", effect(&answer)),
            );
        }
        RunGesture::Archive {
            run_id,
            force,
            dry_run,
            json,
        } => super::run_archive::run_archive(&daemon, &run_id, force, dry_run, json)?,
        RunGesture::RetryTeardown { run_id, json } => {
            let answer = command(&daemon, &run_id, json!({ "kind": "retry_teardown" }))?;
            said(
                &answer,
                json,
                &format!("{run_id}: its teardown is queued again"),
            );
        }
        RunGesture::PurgeCaches { run_id, json } => {
            let answer = command(&daemon, &run_id, json!({ "kind": "purge_caches" }))?;
            said(&answer, json, &purged_line(&run_id, &answer));
        }
        RunGesture::Forget { run_id, json } => {
            let answer = value(daemon.delete(&format!("/runs/{}", segment(&run_id)), None)?)?;
            said(&answer, json, &format!("{run_id} forgotten"));
        }
        RunGesture::Rename { run_id, name, json } => {
            let answer = command(
                &daemon,
                &run_id,
                json!({ "kind": "rename_run", "name": name }),
            )?;
            let line = if name.is_empty() {
                format!("{run_id} name cleared")
            } else {
                format!("{run_id} renamed {name}")
            };
            said(&answer, json, &line);
        }
        RunGesture::Repos {
            run_id,
            add,
            read_only,
            remove,
            json,
        } => {
            let answer = edit_repos(&daemon, &run_id, &add, read_only, &remove)?;
            said(&answer, json, &format!("{run_id} repositories updated"));
        }
        RunGesture::Inject {
            run_id,
            path,
            content,
            file,
            json,
        } => {
            let content = match (content, file) {
                (Some(content), _) => content,
                (None, Some(file)) => read_text(&file)?,
                (None, None) => unreachable!("clap requires --content or --file"),
            };
            let body = json!({ "kind": "inject_artifact", "path": path, "content": content });
            let answer = command(&daemon, &run_id, body)?;
            said(&answer, json, &format!("{run_id} {path} written"));
        }
        RunGesture::ForceRoute {
            run_id,
            from,
            to,
            json,
        } => {
            let body = json!({ "kind": "force_route", "from": from, "target": to });
            let answer = command(&daemon, &run_id, body)?;
            let did = format!("{}{}", waits(&answer), effect(&answer));
            let line = format!("{run_id} routed from {from} to {to}{did}");
            said(&answer, json, &line);
        }
        RunGesture::Region {
            run_id,
            region_id,
            end: _,
            bump,
            max,
            max_cost,
            json,
        } => {
            let (body, line) = match (bump, max, max_cost) {
                (_, _, Some(CostCap(usd))) => (
                    json!({ "kind": "set_region_max_cost", "region_id": region_id, "max_cost_usd": usd }),
                    match usd {
                        Some(usd) => format!("{region_id} cost capped at ${usd}"),
                        None => format!("{region_id} cost cap removed"),
                    },
                ),
                (Some(n), _, _) => (
                    json!({ "kind": "bump_region", "region_id": region_id, "additional_iter": n }),
                    format!("{region_id} given {n} more lap(s)"),
                ),
                (None, Some(n), _) => (
                    json!({ "kind": "set_region_max_iter", "region_id": region_id, "max_iter": n }),
                    format!("{region_id} capped at {n} lap(s)"),
                ),
                (None, None, None) => (
                    json!({ "kind": "end_region", "region_id": region_id }),
                    format!("{region_id} ended"),
                ),
            };
            let answer = command(&daemon, &run_id, body)?;
            said(&answer, json, &format!("{line}{}", effect(&answer)));
        }
        RunGesture::Manager {
            switch,
            run_id,
            json,
        } => {
            let answer = match switch {
                Switch::Start => {
                    daemon.post(&format!("/runs/{}/manager/start", segment(&run_id)), None)?
                }
                Switch::Stop => {
                    daemon.post(&format!("/runs/{}/manager/stop", segment(&run_id)), None)?
                }
            };
            let answer = value(answer)?;
            let verb = match switch {
                Switch::Start => "started",
                Switch::Stop => "stopped",
            };
            said(&answer, json, &format!("{run_id} manager {verb}"));
        }
        RunGesture::Pipeline { action } => run_run_pipeline(&daemon, action)?,
    }
    Ok(())
}
