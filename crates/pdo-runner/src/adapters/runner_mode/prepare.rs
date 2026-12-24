//! The preparation of a Run on this Runner: its clone, then its Dossier privé.

use tracing::info;

use super::{ClonedRun, RunnerSide};
use crate::domain::contract::{PrepareRun, RunPrepared};

/// Clone the Run ([`clone_run`]) and hold it.
pub(super) fn prepare_run(side: &RunnerSide, prepare: PrepareRun) -> anyhow::Result<RunPrepared> {
    let started = std::time::Instant::now();
    let (workspace_root, served) =
        super::clone::clone_run(&side.options.root, &side.references, &prepare)?;
    side.embedded.private_dir(&prepare.run_id)?;
    let took = started.elapsed();
    side.runs.lock().unwrap_or_else(|e| e.into_inner()).insert(
        prepare.run_id.clone(),
        ClonedRun {
            workspace_root: workspace_root.clone(),
            url: prepare.clone_url.clone(),
            git_env: prepare.git_env.clone(),
        },
    );
    info!(
        "run {}: cloned from {} under {} in {:.2} s{}",
        prepare.run_id,
        super::reference::redact(&prepare.clone_url),
        workspace_root.display(),
        took.as_secs_f64(),
        served.map_or(String::new(), |s| format!(
            ", its reference repository {}",
            s.as_str()
        ))
    );
    Ok(RunPrepared {
        workspace_root,
        took_ms: Some(took.as_millis() as u64),
        reference: served.map(|s| s.as_str().to_string()),
    })
}
