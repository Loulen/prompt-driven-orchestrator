//! The daemon's end of the Point de reprise (ADR-0133): ask the Runner to
//! push a node's work in progress, or to restore it on its clone; send it the
//! conversation the mirror holds, moved to its own path; delete the hidden
//! refs of a Run from its remote. Only to a Runner that speaks revision 2.

use std::path::Path;

use anyhow::Context;
use pdo_kernel::extension_host::GitAddress;
use pdo_workspace::domain::remote::shown_remote;
use tracing::{debug, info};

use super::runs::run_origin;
use super::RemoteRunner;
use crate::adapters::files::{self, BranchAddress};
use crate::adapters::{resume_point, transcript_files};
use crate::application::registry::FormerRunner;
use crate::domain::contract::{
    CloneState, ConversationQuery, FileBlob, PushedResumePoint, RunnerRequest,
};
use crate::domain::placement::without_repository;
use crate::domain::resume_point::AsideQuery;

impl RemoteRunner {
    /// Whether the Runner keeps a Point de reprise (revision 2): asked of
    /// the open link, opened when there is none.
    fn keeps_resume_points(&self) -> anyhow::Result<bool> {
        let link = self.link()?;
        let state = self.state();
        let current = state
            .link
            .as_ref()
            .is_some_and(|l| std::sync::Arc::ptr_eq(l, &link));
        Ok(current && state.revision >= crate::domain::contract::RESUME_POINT_REVISION)
    }

    /// Push the Point de reprise of `working_dir` (the daemon's path) as
    /// `git_ref`; the annex conversations of `conversation` (its paths the
    /// daemon's) written into the mirror. The commit, `None` when the Runner
    /// keeps none, or for a Run without a repository, whose conversation and
    /// artifacts alone reach the daemon.
    pub(super) fn push_resume_point_of(
        &self,
        run_id: &str,
        (working_dir, git_ref, message): (&Path, &str, &str),
        conversation: Option<&ConversationQuery>,
    ) -> anyhow::Result<Option<String>> {
        if !self.keeps_resume_points()? {
            debug!(
                "run {run_id}: the Runner `{}` keeps no Point de reprise",
                self.name
            );
            return Ok(None);
        }
        let placement = self.placement(run_id)?;
        let value = self.request(
            RunnerRequest::PushResumePoint {
                run_id: run_id.to_string(),
                working_dir: placement.to_runner(working_dir),
                git_ref: git_ref.to_string(),
                message: message.to_string(),
                conversation: conversation.map(|query| ConversationQuery {
                    working_dir: placement.to_runner(&query.working_dir),
                    claude_root: query.claude_root.as_deref().map(|r| placement.to_runner(r)),
                    ..query.clone()
                }),
            },
            self.wiring.timeouts.long,
        )?;
        let pushed: PushedResumePoint = serde_json::from_value(value)?;
        if let Some(query) = conversation.filter(|_| !pushed.annexes.is_empty()) {
            let mirror = Self::mirror_transcripts(&placement.daemon_root, run_id);
            let stores = pdo_sandbox::adapters::staging::stores::HarnessStores::from_home(&mirror);
            let folder = pdo_harness::adapters::transcripts::conversation_dir_name(
                &query.harness,
                &query.working_dir,
            );
            if let Some(folder) = folder {
                let into = stores.root_for(&query.harness, &mirror).join(folder);
                let written = files::write_all(&into, &pushed.annexes)?;
                debug!("run {run_id}: {written} annex conversation file(s) mirrored");
            }
        }
        Ok(Some(pushed.commit).filter(|commit| !commit.is_empty()))
    }

    /// Restore into `working_dir` (the daemon's path) the newest of `refs`
    /// that carries its HEAD on the Runner: the commit restored.
    pub(super) fn restore_resume_point_of(
        &self,
        run_id: &str,
        working_dir: &Path,
        refs: &[String],
    ) -> anyhow::Result<Option<String>> {
        if !self.keeps_resume_points()? {
            return Ok(None);
        }
        let placement = self.placement(run_id)?;
        if without_repository(&placement.daemon_root, run_id) {
            return Ok(None);
        }
        let value = self.request(
            RunnerRequest::RestoreResumePoint {
                run_id: run_id.to_string(),
                working_dir: placement.to_runner(working_dir),
                refs: refs.to_vec(),
            },
            self.wiring.timeouts.long,
        )?;
        Ok(serde_json::from_value(value)?)
    }

    /// Restore into `working_dir`, the daemon's own (the Run went back to
    /// the embedded Runner), the newest of `refs` that carries its HEAD,
    /// fetched from the Run's remote with its credentials here: the commit
    /// restored.
    pub(super) fn restore_resume_point_on_daemon_of(
        &self,
        run_id: &str,
        working_dir: &Path,
        refs: &[String],
        former: &FormerRunner,
    ) -> anyhow::Result<Option<String>> {
        let Some(address) = self.address_of_former(run_id, former) else {
            return Ok(None);
        };
        let (url, env) = self.git_for_former(run_id, former, &address, &address.fetch);
        let restored = resume_point::restore(working_dir, &url, refs, &env)?;
        if let Some(commit) = &restored {
            info!(
                "run {run_id}: Point de reprise {commit} restored on the daemon in {}",
                working_dir.display()
            );
        }
        Ok(restored)
    }

    /// Send the Runner the conversation `query` names, as the mirror holds it
    /// for its working directory (the daemon's path), with its annex
    /// conversations, written where that harness reads it for the Runner's
    /// own path (under its frozen `claude_root`, when it has one). `false`
    /// when the mirror holds none, or the Runner keeps no Point de reprise.
    pub(super) fn send_conversation_of(&self, query: &ConversationQuery) -> anyhow::Result<bool> {
        let (run_id, harness, working_dir) = (
            query.run_id.as_str(),
            query.harness.as_str(),
            &query.working_dir,
        );
        let Some(session_id) = query.session_id.as_deref() else {
            return Ok(false);
        };
        let placement = self.placement(run_id)?;
        let found =
            crate::application::sandboxes::mirrored_conversation(query, &placement.daemon_root);
        if found.is_empty() || !self.keeps_resume_points()? {
            return Ok(false);
        }
        let on_runner = placement.to_runner(working_dir);
        let mut blobs = Vec::with_capacity(found.len());
        for (path, rel) in found {
            let bytes = self.moved_in_mirror(harness, &path, &on_runner)?;
            blobs.push(FileBlob {
                path: rel,
                bytes: files::gzip(&bytes),
                gzip: true,
                link: None,
                overwrite: true,
                dir: false,
            });
        }
        let count = blobs.len();
        self.request(
            RunnerRequest::WriteConversation {
                run_id: run_id.to_string(),
                harness: harness.to_string(),
                working_dir: on_runner,
                claude_root: query.claude_root.as_deref().map(|r| placement.to_runner(r)),
                files: blobs,
            },
            self.wiring.timeouts.long,
        )?;
        info!(
            "run {run_id}: conversation {session_id} ({count} file(s)) sent to the Runner `{}`",
            self.name
        );
        Ok(true)
    }

    /// What the Runner is sent of `path`, a file of the mirror: moved to its
    /// `working_dir`. The mirror then holds those very bytes (CORE-763): the
    /// deltas by offset go on from its length, and `pi`'s header, rewritten,
    /// may be longer or shorter.
    fn moved_in_mirror(
        &self,
        harness: &str,
        path: &Path,
        working_dir: &Path,
    ) -> anyhow::Result<Vec<u8>> {
        let _writing = self.transcripts.lock().unwrap_or_else(|e| e.into_inner());
        let held = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
        let moved =
            pdo_harness::adapters::transcripts::moved_conversation(harness, &held, working_dir);
        if let (true, Some(folder), Some(name)) = (moved != held, path.parent(), path.file_name()) {
            transcript_files::append_confined(folder, &name.to_string_lossy(), &moved, true)?;
        }
        Ok(moved)
    }

    /// Delete every hidden ref of the Run from its remote, from the
    /// daemon's repository, with its creator's credentials.
    pub(super) fn delete_resume_points_of(
        &self,
        run_id: &str,
        former: &FormerRunner,
    ) -> anyhow::Result<usize> {
        let Some(address) = self.address_of_former(run_id, former) else {
            return Ok(0);
        };
        let (url, env) = self.git_for_former(run_id, former, &address, &address.push);
        resume_point::delete_run(&former.repo, &url, run_id, &env)
    }

    /// What the hidden refs of the Run hold that no branch does, read in the
    /// daemon's repository, with its creator's credentials.
    pub(super) fn work_set_aside_of(
        &self,
        run_id: &str,
        query: &AsideQuery,
        former: &FormerRunner,
    ) -> Result<CloneState, String> {
        let address = self
            .address_of_former(run_id, former)
            .ok_or("its repository has no `origin` any more")?;
        let (url, env) = self.git_for_former(run_id, former, &address, &address.fetch);
        resume_point::held_work(&former.repo, &url, run_id, query, &env)
            .map_err(|e| format!("{e:#}").replace(&url, &shown_remote(&url)))
    }

    /// The remote of a Run this Runner may have forgotten with its
    /// Affectation.
    fn address_of_former(&self, run_id: &str, former: &FormerRunner) -> Option<BranchAddress> {
        self.run_address(run_id)
            .or_else(|| run_origin(&former.repo, run_id))
    }

    /// What the daemon's own git is given to reach `address` at `at`: the URL
    /// and its variables, for the owner of the Run, known here or not.
    fn git_for_former(
        &self,
        run_id: &str,
        former: &FormerRunner,
        address: &BranchAddress,
        at: &GitAddress,
    ) -> (String, Vec<(String, String)>) {
        let mut owner = self.run_owner(run_id);
        owner.learn(former.owner.clone());
        let git = &self.wiring.git;
        let credentials = git.credentials(&address.url, at, &owner, false);
        let url = address.given_with(&credentials).to_string();
        (url, credentials.env.into_iter().collect())
    }
}
