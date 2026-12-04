//! The daemon's copy of a Run on a provided Runner (its **mirror**): what it
//! sends the Runner before a launch, and what it keeps of what the Runner did
//! (the prompt its session read, a Fin de nœud's outputs and transcripts, the
//! transcripts relayed while a node runs).

use std::path::Path;

use anyhow::Context;
use tracing::{info, warn};

use super::RemoteRunner;
use crate::adapters::{files, transcript_files};
use crate::application::workspaces::DeliverRequest;
use crate::domain::contract::{
    MirrorVerdict, NodeCommand, NodeEnded, RunnerRequest, TranscriptDelta, TranscriptLength,
    MAX_DELTA_BYTES,
};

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
        {
            // The whole transcript replaces what the deltas wrote: it is the
            // reference, and no delta of the Tentative is taken after it.
            let _writing = self.transcripts.lock().unwrap_or_else(|e| e.into_inner());
            self.state().transcripts_ended.insert(request.key.clone());
            if !ended.transcripts.is_empty() {
                let dir = Self::mirror_transcripts(&placement.daemon_root, run_id).join(
                    pdo_harness::domain::claude_transcript::cc_project_dirname(
                        &request.node_worktree,
                    ),
                );
                transcript_files::replace_transcripts(&dir, &ended.transcripts)
                    .context("write the node's transcripts into the mirror")?;
            }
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

impl RemoteRunner {
    /// A delta of a live Tentative's transcript, into the mirror where every
    /// read of the Run's transcripts looks: added when it follows the
    /// mirror's length, the file replaced by a restart, refused otherwise.
    /// The answer says the mirror's length; `None` for a Tentative whose Fin
    /// de nœud already wrote the whole transcript.
    pub(super) fn mirror_transcript_delta(
        &self,
        delta: &TranscriptDelta,
    ) -> anyhow::Result<Option<TranscriptLength>> {
        let _writing = self.transcripts.lock().unwrap_or_else(|e| e.into_inner());
        if self.state().transcripts_ended.contains(&delta.key) {
            return Ok(None);
        }
        let placement = self.placement(&delta.key.run_id)?;
        let root = Self::mirror_transcripts(&placement.daemon_root, &delta.key.run_id);
        let stores = pdo_sandbox::adapters::staging::stores::HarnessStores::from_home(&root);
        let conversation = stores.root_for(&delta.harness, &root).join(
            pdo_harness::domain::claude_transcript::cc_project_dirname(
                &placement.to_daemon(&delta.working_dir),
            ),
        );
        let length = transcript_files::confined_len(&conversation, &delta.file)?;
        let verdict = MirrorVerdict::rule(length, delta.offset, delta.restart);
        let length = match verdict {
            MirrorVerdict::Refuse => {
                info!(
                    "runner `{}`: {}: transcript delta at {} refused, the mirror holds {length} \
                     bytes of {}: the Runner sends again from there",
                    self.name, delta.key, delta.offset, delta.file
                );
                length
            }
            MirrorVerdict::Append | MirrorVerdict::Replace => {
                let bytes = transcript_files::gunzip_at_most(&delta.gzip, MAX_DELTA_BYTES)?;
                transcript_files::append_confined(
                    &conversation,
                    &delta.file,
                    &bytes,
                    verdict == MirrorVerdict::Replace,
                )?
            }
        };
        Ok(Some(TranscriptLength {
            key: delta.key.clone(),
            file: delta.file.clone(),
            length,
            accepted: verdict != MirrorVerdict::Refuse,
            restart: delta.restart,
        }))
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
