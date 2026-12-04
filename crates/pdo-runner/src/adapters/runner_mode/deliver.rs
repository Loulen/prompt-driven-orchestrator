//! The delivery of a Tentative on the Runner: committed, merged, pushed,
//! answered with its outputs and transcripts.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{bail, Context};
use tracing::warn;

use super::{ClonedRun, RunnerSide};
use crate::adapters::files;
use crate::application::workspaces::{DeliverRequest, Workspaces};
use crate::domain::contract::{Delivery, FileBlob, NodeEnded, RunnerEvent, Sequenced, WireDeliver};
use crate::domain::push_failure::PUSH_FAILED;

/// Deliver a Tentative's work, push the Run's branch, and answer with the
/// Fin de nœud carrying its outputs and its transcripts.
pub(super) async fn deliver_node(
    side: &Arc<RunnerSide>,
    deliver: WireDeliver,
) -> anyhow::Result<Sequenced> {
    let run = side.run(&deliver.key.run_id)?;
    // The Fin de nœud carries the whole transcript: no delta after it.
    side.transcripts.unfollow(&deliver.key);
    let request = DeliverRequest {
        key: deliver.key.clone(),
        run_worktree: deliver.run_worktree.clone(),
        node_worktree: deliver.node_worktree.clone(),
        isolated: deliver.isolated,
        sub_branch: deliver.sub_branch.clone(),
        spawn_base: deliver.spawn_base.clone(),
        identity: deliver.identity.clone(),
        session_id: deliver.session_id.clone(),
    };
    let mut sequenced = side.embedded.deliver_node(request).await?;
    let RunnerEvent::NodeEnded(ended) = &mut sequenced.event else {
        bail!("a delivery answered with something else than a Fin de nœud");
    };
    let pushes = delivered(&ended.delivery);
    let side2 = side.clone();
    let shipped =
        tokio::task::spawn_blocking(move || -> anyhow::Result<(Vec<FileBlob>, Vec<FileBlob>)> {
            if pushes {
                push_after_delivery(&run, &deliver)?;
            }
            Ok((
                outputs_of(&run.workspace_root, &deliver),
                transcripts_of(&side2.home, &deliver),
            ))
        })
        .await??;
    attach(ended, shipped);
    Ok(sequenced)
}

fn attach(ended: &mut NodeEnded, (outputs, transcripts): (Vec<FileBlob>, Vec<FileBlob>)) {
    ended.outputs = outputs.iter().map(|b| b.path.clone()).collect();
    ended.files = outputs;
    ended.transcripts = transcripts;
}

/// Push the Run's branch (and an isolated node's own) once its work is on
/// it. A conflict delivered nothing: nothing to push.
fn push_after_delivery(run: &ClonedRun, deliver: &WireDeliver) -> anyhow::Result<()> {
    let branch = format!("pdo/run-{}", deliver.key.run_id);
    files::push_branch(&deliver.run_worktree, &run.url, &branch, &run.git_env)
        .context(PUSH_FAILED)?;
    if deliver.isolated && !deliver.sub_branch.is_empty() {
        if let Err(e) = files::push_branch(
            &deliver.run_worktree,
            &run.url,
            &deliver.sub_branch,
            &run.git_env,
        ) {
            warn!("{}: its own branch not pushed: {e:#}", deliver.key);
        }
    }
    Ok(())
}

/// The node iteration's artifacts, relative to the Run's workspace root.
fn outputs_of(workspace_root: &Path, deliver: &WireDeliver) -> Vec<FileBlob> {
    let dir = deliver
        .run_worktree
        .join(".pdo")
        .join("artifacts")
        .join(&deliver.key.node_id)
        .join(format!("iter-{}", deliver.key.iter));
    files::collect(workspace_root, &dir, &|_| true)
}

/// The Tentative's `claude` transcript and its subagents', compressed,
/// relative to its conversation directory.
fn transcripts_of(home: &Path, deliver: &WireDeliver) -> Vec<FileBlob> {
    let Some(sid) = &deliver.session_id else {
        return Vec::new();
    };
    let project = home.join(".claude").join("projects").join(
        pdo_harness::domain::claude_transcript::cc_project_dirname(&deliver.node_worktree),
    );
    let mut blobs: Vec<FileBlob> = Vec::new();
    let main = project.join(format!("{sid}.jsonl"));
    if let Some(blob) = files::gzip_blob(&main, &format!("{sid}.jsonl")) {
        blobs.push(blob);
    }
    let sub = project.join(sid);
    for file in walk(&sub) {
        if let Ok(rel) = file.strip_prefix(&project) {
            if let Some(blob) = files::gzip_blob(&file, &rel.to_string_lossy()) {
                blobs.push(blob);
            }
        }
    }
    blobs
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(walk(&path));
        } else {
            out.push(path);
        }
    }
    out
}

/// Whether a delivery put work on the Run's branch.
fn delivered(delivery: &Delivery) -> bool {
    !matches!(delivery, Delivery::Conflict { .. } | Delivery::NotDelivered)
}
