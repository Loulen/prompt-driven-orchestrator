//! The *Ménage de fin de Run* (ADR-0136), as the run context starts it: at
//! the terminal transition of a Run (its Runner stops its node sessions and
//! the processes left in its workspace, its Pipeline Manager aside) and at
//! its archive (everything, before its workspace goes). A Run on a provided
//! Runner: that Runner is told the Runs it is still entrusted, and tidies
//! the rest itself.

use std::path::PathBuf;

use pdo_runner::application::Runner;
use pdo_runner::domain::end_of_run::RunTidy;
use tracing::warn;

use crate::application::events::reload_run_state;
use crate::application::paths::run_dir;
use crate::Runs;

/// `run_id` reached a terminal state: its Runner tidies it, detached (a
/// process has ten seconds to end). Not a Run reopened since: a launch is
/// written in the log before it is sent, so one sent after the log was read
/// has it read again.
pub async fn tidy_on_terminal(state: &Runs, run_id: &str) {
    let runners = state.runners().clone();
    let (dir, stopping) = loop {
        let read_at = runners.launch_gate().moment();
        let Some((_, run_state)) = reload_run_state(state, run_id).await else {
            warn!("run {run_id}: no end-of-run tidy, its state cannot be read");
            return;
        };
        if run_state.status.is_live() {
            return;
        }
        let gate = runners.launch_gate();
        if let Some(stopping) = gate.stop_unless_launched(run_id, read_at) {
            break (run_dir(state, &run_state), stopping);
        }
    };
    let run_id = run_id.to_string();
    // The relaunch of a session waits for it: it would stop the new agent.
    let tidying = state.tidying.of(&run_id).read_owned().await;
    tokio::task::spawn_blocking(move || {
        runners.end_of_run(&run_id, &dir, RunTidy::Ended, stopping);
        drop(tidying);
    });
}

/// `run_id` is archived: everything of it stops on its Runner, awaited, so
/// that nothing runs in its workspace when it goes.
pub async fn tidy_on_archive(state: &Runs, run_id: &str, dir: PathBuf) {
    let runners = state.runners().clone();
    let id = run_id.to_string();
    let tidied = tokio::task::spawn_blocking(move || {
        let stopping = runners.launch_gate().stop(&id);
        runners.end_of_run(&id, &dir, RunTidy::Gone, stopping)
    })
    .await;
    if let Err(e) = tidied {
        warn!("run {run_id}: the end-of-run tidy of its archive failed: {e}");
    }
}
