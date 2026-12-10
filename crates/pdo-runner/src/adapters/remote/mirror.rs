//! The daemon's copy of a Run on a provided Runner (its **mirror**): what it
//! sends the Runner before a launch, and what it keeps of what the Runner did
//! (the prompt its session read, a Fin de nœud's outputs and transcripts, the
//! transcripts relayed while a node runs).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::Context;
use tracing::{debug, info, warn};

use super::RemoteRunner;
use crate::adapters::{files, transcript_files};
use crate::application::workspaces::DeliverRequest;
use crate::domain::contract::{
    AttemptKey, FileBlob, MirrorVerdict, NodeCommand, NodeEnded, RunnerRequest, SeededSkills,
    TranscriptDelta, TranscriptLength, MAX_DELTA_BYTES,
};
use crate::domain::folder_relay::RelayedFolder;
use crate::domain::seed_batches;

impl RemoteRunner {
    /// The files the daemon wrote for a launch that the Runner must have:
    /// the Run's artifacts (its inputs and the artifacts injected since the
    /// last seed overwrite, the rest only fills what is missing) and the
    /// skills delivered into the working directory. An injection leaves the
    /// ledger once the Runner took the seed, so it overwrites once.
    pub(super) fn seed(&self, run_id: &str, working_dir: &Path) -> anyhow::Result<()> {
        use pdo_workspace::adapters::fs::injected_ledger;
        let placement = self.placement(run_id)?;
        let root = &placement.daemon_root;
        let run_worktree =
            pdo_workspace::domain::worktree_layout::worktree_dir_for_run(root, run_id);
        let injected = injected_ledger::pending(&run_worktree);
        let mut blobs = files::collect(
            root,
            &run_worktree.join(".pdo").join("artifacts"),
            &|rel: &Path| {
                rel.components()
                    .any(|c| c.as_os_str().to_string_lossy().starts_with('_'))
                    || injected_ledger::normalize(rel).is_some_and(|r| injected.contains_key(&r))
            },
        );
        let mut skills = Vec::new();
        for dir in [".agents/skills", ".claude/skills"] {
            blobs.extend(files::collect(root, &working_dir.join(dir), &|_| false));
            skills.extend(delivered_in(working_dir, dir));
        }
        let skills = (!skills.is_empty())
            .then(|| {
                let worktree = working_dir.strip_prefix(root).ok()?;
                Some(SeededSkills {
                    worktree: worktree.to_string_lossy().into_owned(),
                    paths: skills,
                })
            })
            .flatten();
        self.seed_files(run_id, blobs, skills)?;
        // Shipped, or gone from the daemon's disk: nothing left to send.
        if let Err(e) = injected_ledger::forget(&run_worktree, &injected) {
            warn!("run {run_id}: injected artifacts not cleared from the ledger: {e:#}");
        }
        Ok(())
    }

    /// `blobs` to the Runner in as many `Seed`s as it takes for each frame to
    /// stay under what a link carries (ADR-0114 §29), one after the other:
    /// `Ok` once the Runner took every one, the first refusal otherwise.
    /// `skills`, the skills among `blobs` the Runner excludes from git
    /// (CORE-507), go with the last batch: every file is written by then.
    pub(super) fn seed_files(
        &self,
        run_id: &str,
        blobs: Vec<FileBlob>,
        mut skills: Option<SeededSkills>,
    ) -> anyhow::Result<()> {
        let batches = seed_batches::split(blobs, seed_batches::SEED_BATCH_BUDGET_BYTES);
        let count = batches.len();
        if count > 1 {
            debug!("run {run_id}: seed sent in {count} batches");
        }
        for (i, files) in batches.into_iter().enumerate() {
            self.request(
                RunnerRequest::Seed {
                    run_id: run_id.to_string(),
                    files,
                    skills: if i + 1 == count { skills.take() } else { None },
                },
                self.wiring.timeouts.long,
            )
            .with_context(|| format!("seed batch {}/{count} of run {run_id}", i + 1))?;
        }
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
        self.prune_outputs(&placement.daemon_root, &request.key, &ended.files);
        {
            // The whole transcript replaces what the deltas wrote: it is the
            // reference, and no delta of the Tentative is taken after it.
            let _writing = self.transcripts.lock().unwrap_or_else(|e| e.into_inner());
            {
                let mut state = self.state();
                state.transcripts_ended.insert(request.key.clone());
                state.relayed.remove(&request.key);
            }
            if !ended.transcripts.is_empty() {
                let dir = Self::mirror_conversation(
                    &placement.daemon_root,
                    run_id,
                    request
                        .harness
                        .as_deref()
                        .unwrap_or(pdo_harness::registry::CLAUDE),
                    &request.node_worktree,
                )?;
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
    /// What changed in `folder` (its `live/` or its outputs) of Tentative
    /// `key` on the Runner, into the mirror, where the node's live artifacts
    /// are read and its outputs restored from at a relaunch: each file whole
    /// (written aside, then renamed), confined to that folder, a path the
    /// folder does not hold refused (an output said under `live/`). A Run
    /// this Runner does not carry is left alone. Best-effort: logged.
    pub(super) fn mirror_folder(
        &self,
        key: &AttemptKey,
        folder: RelayedFolder,
        blobs: &[FileBlob],
        removed: &[String],
    ) {
        let name = folder.label();
        let Ok(placement) = self.placement(&key.run_id) else {
            debug!("{key}: {name} of a Run not placed on `{}`", self.name);
            return;
        };
        let held = |path: &str| {
            let held = folder.holds(path);
            if !held {
                warn!("{key}: {path} is not among its {name}, refused");
            }
            held
        };
        let within = folder_of(key, folder);
        let blobs: Vec<FileBlob> = blobs
            .iter()
            .filter(|blob| held(&blob.path))
            .map(|blob| FileBlob {
                path: within.join(&blob.path).to_string_lossy().into_owned(),
                overwrite: true,
                ..blob.clone()
            })
            .collect();
        if let Err(e) = files::write_confined(&placement.daemon_root, &within, &blobs) {
            warn!("{key}: {name} not mirrored: {e:#}");
        }
        for path in removed.iter().filter(|p| held(p)) {
            if let Err(e) = files::remove_confined(&placement.daemon_root, &within, path) {
                warn!("{key}: {path} of its {name} not removed from the mirror: {e:#}");
            }
        }
    }

    /// The outputs of Tentative `key` (every port folder of its iteration,
    /// `live/` aside) that its completion or its Fin de nœud (`shipped`, the
    /// whole iteration) no longer carries, out of the mirror: deleted on the
    /// Runner after their last relay. A shipment without any file prunes
    /// nothing (an iteration the Runner could not read is no deletion).
    pub(super) fn prune_outputs(&self, daemon_root: &Path, key: &AttemptKey, shipped: &[FileBlob]) {
        if shipped.is_empty() {
            return;
        }
        let outputs = RelayedFolder::Outputs;
        let iteration = folder_of(key, outputs);
        let kept: HashSet<PathBuf> = shipped.iter().map(|b| PathBuf::from(&b.path)).collect();
        let mut held = Vec::new();
        files_under(&daemon_root.join(&iteration), Path::new(""), &mut held);
        for rel in held {
            let shown = rel.to_string_lossy();
            if !outputs.holds(&shown) || kept.contains(&iteration.join(&rel)) {
                continue;
            }
            match files::remove_confined(daemon_root, &iteration, &shown) {
                Ok(()) => debug!("{key}: {shown} gone on the Runner, pruned from the mirror"),
                Err(e) => warn!("{key}: {shown} not pruned from the mirror: {e:#}"),
            }
        }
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
        let conversation = Self::mirror_conversation(
            &placement.daemon_root,
            &delta.key.run_id,
            &delta.harness,
            &placement.to_daemon(&delta.working_dir),
        )?;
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
                let length = transcript_files::append_confined(
                    &conversation,
                    &delta.file,
                    &bytes,
                    verdict == MirrorVerdict::Replace,
                )?;
                self.state()
                    .relayed
                    .insert(delta.key.clone(), (conversation, delta.file.clone()));
                length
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

impl RemoteRunner {
    /// The folder of the mirror where `harness` keeps the conversations of
    /// `working_dir` (the daemon's path): under the projects root of
    /// `claude`, or the sessions store of `pi`, both in the Run's mirror.
    fn mirror_conversation(
        daemon_root: &Path,
        run_id: &str,
        harness: &str,
        working_dir: &Path,
    ) -> anyhow::Result<std::path::PathBuf> {
        let root = Self::mirror_transcripts(daemon_root, run_id);
        let stores = pdo_sandbox::adapters::staging::stores::HarnessStores::from_home(&root);
        let folder =
            pdo_harness::adapters::transcripts::conversation_dir_name(harness, working_dir)
                .ok_or_else(|| {
                    anyhow::anyhow!("`{harness}` keeps no conversation by working directory")
                })?;
        Ok(stores.root_for(harness, &root).join(folder))
    }
}

impl RemoteRunner {
    /// At a new link, the length the mirror holds of every file relayed for
    /// a live Tentative: the Runner resumes from there at its next beat
    /// instead of waiting for the answers the old link lost. Said as a
    /// refusal (`accepted: false`), the answer that moves the Runner to the
    /// daemon's length.
    pub(super) fn tell_mirror_lengths(
        &self,
        link: &std::sync::Arc<dyn pdo_extension_api::FrameLink>,
    ) {
        let relayed: Vec<_> = {
            let state = self.state();
            state
                .relayed
                .iter()
                .filter(|(key, _)| !state.transcripts_ended.contains(key))
                .map(|(key, at)| (key.clone(), at.clone()))
                .collect()
        };
        let _writing = self.transcripts.lock().unwrap_or_else(|e| e.into_inner());
        for (key, (conversation, file)) in relayed {
            let Ok(length) = transcript_files::confined_len(&conversation, &file) else {
                continue;
            };
            // In the version the link settled on, like every frame it sends.
            let _ = self.send_on(
                link,
                &crate::domain::contract::ToRunner::TranscriptLength(TranscriptLength {
                    key,
                    file,
                    length,
                    accepted: false,
                    restart: false,
                }),
            );
        }
    }
}

/// The skills delivered under `dir` of `working_dir` (one entry each,
/// relative to `working_dir`): the Runner excludes them from git there, the
/// versioned ones aside. In a checkout (the mirror of the Run's worktree),
/// those its manifest records as delivered; in the mirror's plain folder of
/// a sub-worktree, everything there, which only the daemon wrote.
fn delivered_in(working_dir: &Path, dir: &str) -> Vec<String> {
    let recorded = working_dir.join(".git").exists().then(|| {
        pdo_workspace::adapters::git::manifest::materialized_paths(working_dir)
            .unwrap_or_default()
            .into_iter()
            .map(|path| String::from_utf8_lossy(&path).into_owned())
            .collect::<std::collections::BTreeSet<String>>()
    });
    let mut names: Vec<String> = std::fs::read_dir(working_dir.join(dir))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| format!("{dir}/{}", entry.file_name().to_string_lossy()))
        .filter(|path| recorded.as_ref().is_none_or(|r| r.contains(path)))
        .collect();
    names.sort();
    names
}

/// The regular files under `dir` (paths relative to it, prefixed by `rel`),
/// links aside: what the mirror holds of a folder, its contents unread.
fn files_under(dir: &Path, rel: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(meta) = std::fs::symlink_metadata(entry.path()) else {
            continue;
        };
        let rel = rel.join(entry.file_name());
        if meta.is_dir() {
            files_under(&entry.path(), &rel, out);
        } else if meta.is_file() {
            out.push(rel);
        }
    }
}

/// `folder` of Tentative `key` in the daemon's repository: its iteration's
/// folder, or the one `folder` has in it.
pub(super) fn folder_of(key: &AttemptKey, folder: RelayedFolder) -> PathBuf {
    folder.under(
        &artifacts_of(&key.run_id)
            .join(&key.node_id)
            .join(format!("iter-{}", key.iter)),
    )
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
