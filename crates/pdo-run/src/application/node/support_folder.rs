//! What the folder of an Agent de support holds before its agent starts or
//! resumes: its instructions, in the files the harnesses load from their
//! working folder, and its skills beside them. Written in the daemon's copy,
//! then sent to the Runner that holds the Run.

use std::path::{Path, PathBuf};

use pdo_kernel::extension_host::NodeContribution;
use pdo_session::domain::support::{
    support_instructions_import_path, support_instructions_path, SUPPORT_INSTRUCTIONS_IMPORT,
};

use crate::application::session_run::book::place_of;
use crate::domain::set_aside::session_folder_may_not_last;
use crate::domain::state::RunState;
use crate::Runs;

/// Whether the agent of `run` is an Agent de support.
pub(super) fn is_support(run: &RunState) -> bool {
    run.session
        .as_ref()
        .is_some_and(|session| session.is_support())
}

/// What the agent of `run` is told of its folder when it may be empty after a
/// Mise de côté: only a Run without a repository, on a provided Runner.
pub(super) fn may_not_last(runs: &Runs, run: &RunState, live_dir: &Path) -> Option<String> {
    let provided = runs.runners().runner_of(&run.run_id).is_some();
    (provided && run.place.no_repo).then(|| {
        let note = session_folder_may_not_last(&live_dir.to_string_lossy());
        pdo_harness::steering::runtime_message(&note)
    })
}

/// Write what the Agent de support of `run` reads in `cwd`, when it is one:
/// what the extensions say (`contribution`), its instructions, then that its folder
/// may not last.
/// `Err` says why its agent must not start without it.
pub(super) async fn write(
    runs: &Runs,
    run: &RunState,
    cwd: &Path,
    contribution: &NodeContribution,
) -> Result<(), String> {
    if !is_support(run) {
        return Ok(());
    }
    let run_id = run.run_id.as_str();
    let away = runs.runners().runner_of(run_id).is_some();
    std::fs::create_dir_all(cwd).map_err(|e| format!("could not create {}: {e}", cwd.display()))?;
    let mut instructions = runs.support.instructions(cwd, away).await?;
    let live_dir = place_of(&runs.repo_root, run).map(|place| place.live_dir);
    if let Some(note) = live_dir.and_then(|dir| may_not_last(runs, run, &dir)) {
        instructions = format!("{}\n\n{note}\n", instructions.trim_end());
    }
    let files = [
        (
            support_instructions_path(cwd),
            contribution.above(instructions),
        ),
        (
            support_instructions_import_path(cwd),
            SUPPORT_INSTRUCTIONS_IMPORT.to_string(),
        ),
    ];
    let mut written = Vec::new();
    for (path, text) in files {
        std::fs::write(&path, text)
            .map_err(|e| format!("could not write {}: {e}", path.display()))?;
        written.extend(path.file_name().map(PathBuf::from));
    }
    let (link, run_id) = (runs.runner_link().runner().clone(), run_id.to_string());
    let sent = tokio::task::spawn_blocking(move || link.send_files(&run_id, &written)).await;
    sent.map_err(|e| e.to_string())?
        .map_err(|e| format!("its instructions did not reach its Runner: {e:#}"))
}
