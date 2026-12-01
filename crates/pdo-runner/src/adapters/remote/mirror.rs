//! The daemon's copy of a Run on a provided Runner (its **mirror**): what it
//! sends the Runner before a launch, and what it keeps of what the Runner did
//! (the prompt its session read, a Fin de nœud's outputs and transcripts).

use std::path::Path;

use anyhow::Context;
use tracing::{info, warn};

use super::RemoteRunner;
use crate::adapters::files;
use crate::application::workspaces::DeliverRequest;
use crate::domain::contract::{NodeCommand, NodeEnded, RunnerRequest};

impl RemoteRunner {
    /// The files the daemon wrote for a launch that the Runner must have:
    /// the Run's artifacts (its inputs overwrite, the rest only fills what is
    /// missing) and the skills delivered into the working directory.
    pub(super) fn seed(&self, run_id: &str, working_dir: &Path) -> anyhow::Result<()> {
        let placement = self.placement(run_id)?;
        let root = &placement.daemon_root;
        let run_worktree =
            pdo_workspace::domain::worktree_layout::worktree_dir_for_run(root, run_id);
        let mut blobs = files::collect(
            root,
            &run_worktree.join(".pdo").join("artifacts"),
            &|rel: &Path| {
                rel.components()
                    .any(|c| c.as_os_str().to_string_lossy().starts_with('_'))
            },
        );
        for skills in [".agents/skills", ".claude/skills"] {
            blobs.extend(files::collect(root, &working_dir.join(skills), &|_| false));
        }
        if blobs.is_empty() {
            return Ok(());
        }
        self.request(
            RunnerRequest::Seed {
                run_id: run_id.to_string(),
                files: blobs,
            },
            self.wiring.timeouts.long,
        )?;
        Ok(())
    }

    /// The prompt the session read, kept in the daemon's copy of the Run.
    /// Best-effort: the launch happened.
    pub(super) fn mirror_prompt(&self, command: &NodeCommand) {
        let Ok(p) = self.placement(&command.key.run_id) else {
            return;
        };
        // A Run on a provided Runner keeps its run dir in its repository.
        let run_dir = pdo_workspace::domain::worktree_layout::default_run_dir(
            &p.daemon_root,
            &command.key.run_id,
        );
        let path = pdo_session::domain::names::mirrored_prompt_path(
            &run_dir,
            &command.key.node_id,
            command.key.iter,
        );
        let written = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, &command.prompt));
        if let Err(e) = written {
            warn!(
                "{}: prompt not mirrored at {}: {e}",
                command.key,
                path.display()
            );
        }
    }

    /// The outputs and transcripts a Fin de nœud carried, into the mirror;
    /// then the mirror on the Runner's branch.
    pub(super) fn mirror_node_end(
        &self,
        request: &DeliverRequest,
        ended: &NodeEnded,
    ) -> anyhow::Result<()> {
        let run_id = &request.key.run_id;
        let placement = self.placement(run_id)?;
        files::write_confined(&placement.daemon_root, &artifacts_of(run_id), &ended.files)
            .context("write the node's outputs into the mirror")?;
        if !ended.transcripts.is_empty() {
            let dir = Self::mirror_transcripts(&placement.daemon_root, run_id).join(
                pdo_harness::domain::claude_transcript::cc_project_dirname(&request.node_worktree),
            );
            files::write_confined(&dir, Path::new(""), &ended.transcripts)
                .context("write the node's transcripts into the mirror")?;
        }
        if ended.commit.is_some() {
            let head = self.follow(run_id)?;
            info!("run {run_id}: mirror at {head} after {}", request.key);
            if request.isolated {
                if let Some(url) = self.run_url(run_id) {
                    let env = self.git_env(run_id, &url, false);
                    if let Err(e) =
                        files::fetch_branch(&placement.daemon_root, &url, &request.sub_branch, &env)
                    {
                        warn!(
                            "run {run_id}: sub-branch {} not mirrored: {e:#}",
                            request.sub_branch
                        );
                    }
                }
            }
        }
        Ok(())
    }
}

/// Where a Runner may write in the daemon's repository for a Run: its
/// artifacts, relative to the repository.
pub(super) fn artifacts_of(run_id: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(".pdo")
        .join("runs")
        .join(run_id)
        .join("worktree")
        .join(pdo_workspace::domain::worktree_layout::RUN_ARTIFACTS_RELATIVE)
}
