//! The delivery of a Tentative on the Runner: committed, merged, pushed,
//! answered with its outputs and transcripts.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{bail, Context};
use tracing::warn;

use super::transcripts::Closing;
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
        harness: deliver.harness.clone(),
        names: deliver.names.clone(),
    };
    // Without a repository, no branch to deliver onto: its outputs and its
    // transcripts alone.
    let mut sequenced = match &run.url {
        Some(_) => side.embedded.deliver_node(request).await?,
        None => super::no_repository::node_ended(side, &deliver),
    };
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
            let (transcripts, closing) = transcripts_of(&side2.home, &deliver);
            let (outputs, transcripts) = shipped_of(&run.workspace_root, &deliver, transcripts);
            // Its last delta starts where the main file shipped ends, when it
            // shipped (CORE-581).
            if let Some(closing) = closing.filter(|c| transcripts.iter().any(|b| b.path == c.file))
            {
                side2.transcripts.close(&deliver.key, closing);
            }
            Ok((outputs, transcripts))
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
/// it. A conflict delivered nothing: nothing to push; nor does a Run without
/// a repository.
fn push_after_delivery(run: &ClonedRun, deliver: &WireDeliver) -> anyhow::Result<()> {
    let Some(url) = &run.url else {
        return Ok(());
    };
    let branch = format!("pdo/run-{}", deliver.key.run_id);
    files::push_branch(&deliver.run_worktree, url, &branch, &run.git_env).context(PUSH_FAILED)?;
    if deliver.isolated && !deliver.sub_branch.is_empty() {
        if let Err(e) = files::push_branch(
            &deliver.run_worktree,
            url,
            &deliver.sub_branch,
            &run.git_env,
        ) {
            warn!("{}: its own branch not pushed: {e:#}", deliver.key);
        }
    }
    Ok(())
}

/// The node iteration's artifacts, relative to the Run's workspace root, and
/// its `transcripts`, within what one message carries together: an artifact
/// left on the Runner leaves a note in its place.
fn shipped_of(
    workspace_root: &Path,
    deliver: &WireDeliver,
    transcripts: Vec<FileBlob>,
) -> (Vec<FileBlob>, Vec<FileBlob>) {
    let dir = deliver
        .run_worktree
        .join(".pdo")
        .join("artifacts")
        .join(&deliver.key.node_id)
        .join(format!("iter-{}", deliver.key.iter));
    files::shipped_in_one_message(workspace_root, &dir, transcripts)
}

/// The Tentative's transcript (and its subagents' for `claude`),
/// compressed, relative to its harness's conversation directory: `claude`'s
/// project directory, `pi`'s session folder. Nothing for a harness whose
/// conversation does not follow the working directory. With what it shipped
/// of the main file, where its last delta starts.
fn transcripts_of(home: &Path, deliver: &WireDeliver) -> (Vec<FileBlob>, Option<Closing>) {
    let Some(sid) = &deliver.session_id else {
        return (Vec::new(), None);
    };
    let harness = deliver
        .harness
        .as_deref()
        .unwrap_or(pdo_harness::registry::CLAUDE);
    let Some(folder) =
        pdo_harness::adapters::transcripts::conversation_dir_name(harness, &deliver.node_worktree)
    else {
        return (Vec::new(), None);
    };
    let claude_root = home.join(".claude").join("projects");
    let stores = pdo_sandbox::adapters::staging::stores::HarnessStores::from_home(home);
    let store = stores.root_for(harness, &claude_root);
    let project = store.join(folder);
    let mut blobs: Vec<FileBlob> = Vec::new();
    let mut closing = None;
    let main = pdo_harness::adapters::transcripts::resolve_transcript(
        harness,
        store,
        &deliver.node_worktree,
        Some(sid),
    );
    if let Some(main) = main {
        if let (Ok(rel), Ok(bytes)) = (main.strip_prefix(&project), std::fs::read(&main)) {
            let file = rel.to_string_lossy().to_string();
            blobs.push(FileBlob {
                path: file.clone(),
                bytes: files::gzip(&bytes),
                gzip: true,
                link: None,
                overwrite: true,
                dir: false,
            });
            closing = Some(Closing {
                harness: harness.to_string(),
                working_dir: deliver.node_worktree.clone(),
                path: main.clone(),
                file,
                shipped: bytes.len() as u64,
            });
        }
    }
    if harness == pdo_harness::registry::CLAUDE {
        let sub = project.join(sid);
        for file in walk(&sub) {
            if let Ok(rel) = file.strip_prefix(&project) {
                if let Some(blob) = files::gzip_blob(&file, &rel.to_string_lossy()) {
                    blobs.push(blob);
                }
            }
        }
    }
    (blobs, closing)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::contract::AttemptKey;

    fn deliver(harness: Option<&str>, worktree: &Path) -> WireDeliver {
        WireDeliver {
            key: AttemptKey::new("r", "n", 1, 1),
            run_worktree: worktree.to_path_buf(),
            node_worktree: worktree.to_path_buf(),
            isolated: false,
            sub_branch: String::new(),
            spawn_base: None,
            identity: Default::default(),
            session_id: Some("sid".into()),
            harness: harness.map(String::from),
            names: None,
        }
    }

    fn names(blobs: &[FileBlob]) -> Vec<&str> {
        blobs.iter().map(|b| b.path.as_str()).collect()
    }

    #[test]
    fn the_fin_de_noeud_ships_the_transcript_from_its_harness_folder() {
        let home = tempfile::tempdir().unwrap();
        let worktree = home.path().join("runs/r/worktree");
        let claude = home.path().join(".claude/projects").join(
            pdo_harness::claude_transcript::encode_working_dir(&worktree),
        );
        std::fs::create_dir_all(claude.join("sid/subagents")).unwrap();
        std::fs::write(claude.join("sid.jsonl"), "c\n").unwrap();
        std::fs::write(claude.join("sid/subagents/a.jsonl"), "s\n").unwrap();
        let pi = home
            .path()
            .join(".pi/agent/sessions")
            .join(pdo_harness::pi_session::session_dir_name(&worktree));
        std::fs::create_dir_all(&pi).unwrap();
        std::fs::write(pi.join("2026-12-04T10-00-00-000Z_sid.jsonl"), "p\n").unwrap();

        // No harness said: `claude`, as an older daemon asks.
        let (mut shipped, closing) = transcripts_of(home.path(), &deliver(None, &worktree));
        let closing = closing.unwrap();
        assert_eq!((closing.file.as_str(), closing.shipped), ("sid.jsonl", 2));
        shipped.sort_by(|a, b| a.path.cmp(&b.path));
        assert_eq!(names(&shipped), vec!["sid.jsonl", "sid/subagents/a.jsonl"]);
        let (pi, closing) = transcripts_of(home.path(), &deliver(Some("pi"), &worktree));
        assert_eq!(names(&pi), vec!["2026-12-04T10-00-00-000Z_sid.jsonl"]);
        assert_eq!(closing.unwrap().harness, "pi");
        let (copilot, closing) = transcripts_of(home.path(), &deliver(Some("copilot"), &worktree));
        assert!(copilot.is_empty() && closing.is_none());
    }
}
