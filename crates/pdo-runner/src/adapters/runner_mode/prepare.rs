//! The preparation of a Run on this Runner: its clone, then its Dossier privé,
//! and the Secrets confiés that reach it there.

use tracing::info;

use super::{ClonedRun, RunnerSide};
use crate::application::secrets::Secrets;
use crate::domain::contract::{PrepareRun, Reply, RunPrepared, SecretOp};

/// Clone the Run ([`clone_run`](super::clone::clone_run)), or make its folder
/// when it has no repository, and hold it.
pub(super) fn prepare_run(side: &RunnerSide, prepare: PrepareRun) -> anyhow::Result<RunPrepared> {
    let started = std::time::Instant::now();
    let root = &side.options.root;
    let (workspace_root, served, kept_folder) = match &prepare.clone_url {
        Some(url) => {
            let (cloned, served) = super::clone::clone_run(root, &side.references, &prepare, url)?;
            (cloned, served, false)
        }
        None => {
            let (run_dir, kept) = super::no_repository::make_folder(root, &prepare)?;
            (run_dir, None, kept)
        }
    };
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
        "run {}: {} under {} in {:.2} s{}",
        prepare.run_id,
        match &prepare.clone_url {
            Some(url) => format!("cloned from {}", super::reference::redact(url)),
            None if kept_folder => "without repository, its folder kept".into(),
            None => "without repository, its folder made".into(),
        },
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
        kept_folder,
    })
}

/// One gesture on the secrets of `run_id`, a Run cloned here.
pub(super) fn secret_op(side: &RunnerSide, run_id: &str, op: SecretOp) -> Reply {
    if let Err(e) = side.run(run_id) {
        return Reply::err(format!("{e:#}"));
    }
    match op {
        SecretOp::Put { name, value } => {
            Reply::from_result(side.embedded.put_secret(run_id, &name, &value))
        }
        SecretOp::Names => Reply::from_result(side.embedded.secret_names(run_id)),
    }
}
