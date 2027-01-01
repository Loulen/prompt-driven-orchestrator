//! The Point de reprise of a Run on a provided Runner (ADR-0133), routed to
//! the Runner the Run is on. A Run on the embedded Runner keeps none: its
//! work and its conversations are on the daemon's disk; one that came back
//! there from a lost Runner takes the last Point de reprise and conversation
//! that Runner left (CORE-528).

use std::path::{Path, PathBuf};

use anyhow::Context;
use pdo_extension_api::RunnerId;
use pdo_harness::adapters::transcripts::{conversation_dir_name, moved_conversation};
use tracing::info;

use crate::application::relay::RunOwner;
use crate::application::sandboxes::mirrored_conversation;
use crate::domain::contract::{CloneState, ConversationQuery};
use crate::domain::resume_point::AsideQuery;

/// The provided Runner a Run left, with what it needs to act on the Run's
/// remote once more: it forgot the Run with its Affectation (a Mise de côté,
/// a restart of the daemon).
#[derive(Debug, Clone)]
pub struct FormerRunner {
    pub id: RunnerId,
    /// For whom the git operations of the Run are made.
    pub owner: RunOwner,
    /// The daemon's repository of the Run.
    pub repo: PathBuf,
}

/// What the registry asks a Run's provided Runner about its Point de reprise.
impl super::RunnerRegistry {
    /// Push the Point de reprise of `working_dir` (the daemon's path) as
    /// `git_ref`: `None` for a Run on the embedded Runner, else the Runner's
    /// answer (the commit, `None` when it keeps no Point de reprise).
    pub fn push_resume_point(
        &self,
        run_id: &str,
        working_dir: &Path,
        git_ref: &str,
        message: &str,
        conversation: Option<&ConversationQuery>,
    ) -> Option<anyhow::Result<Option<String>>> {
        let provided = self.provided_for(run_id)?;
        Some(provided.push_resume_point(run_id, working_dir, git_ref, message, conversation))
    }

    /// Restore into `working_dir` the newest of `refs` that carries its HEAD,
    /// on the Run's provided Runner; on the embedded Runner, on the daemon's
    /// disk, fetched with the Run's credentials on `last`, the provided Runner
    /// it was on before it moved back (CORE-528). The commit restored, `None`
    /// when none applies, or on the embedded Runner without `last`.
    pub fn restore_resume_point(
        &self,
        run_id: &str,
        working_dir: &Path,
        refs: &[String],
        last: Option<&FormerRunner>,
    ) -> anyhow::Result<Option<String>> {
        if let Some(provided) = self.provided_for(run_id) {
            return provided.restore_resume_point(run_id, working_dir, refs);
        }
        match last.and_then(|last| Some((self.provided(&last.id)?, last))) {
            Some((provided, last)) => {
                provided.restore_resume_point_on_daemon(run_id, working_dir, refs, last)
            }
            None => Ok(None),
        }
    }

    /// Send the Run's provided Runner the conversation the mirror holds:
    /// `false` on the embedded Runner, or when there is none to send.
    pub fn send_conversation(&self, query: &ConversationQuery) -> anyhow::Result<bool> {
        match self.provided_for(&query.run_id) {
            Some(provided) => provided.send_conversation(query),
            None => Ok(false),
        }
    }

    /// Whether the mirror of the daemon's repository `daemon_root` holds the
    /// conversation `query` names (its paths the daemon's): what a node whose
    /// Run must leave a lost Runner can resume, wherever it goes (CORE-528).
    pub fn mirror_holds_conversation(&self, query: &ConversationQuery, daemon_root: &Path) -> bool {
        !mirrored_conversation(query, daemon_root).is_empty()
    }

    /// Copy the conversation `query` names (its paths the daemon's), as the
    /// mirror of the daemon's repository `daemon_root` holds it with its
    /// annexes, where `query.harness` reads it on the embedded Runner: under
    /// `query.claude_root` when the resumed session is given one, else the
    /// Run's own store (CORE-528). `false` when the mirror holds none. A Run
    /// that leaves a provided Runner is never sandboxed.
    pub fn place_conversation_on_daemon(
        &self,
        query: &ConversationQuery,
        daemon_root: &Path,
    ) -> anyhow::Result<bool> {
        let (run_id, harness, working_dir) = (
            query.run_id.as_str(),
            query.harness.as_str(),
            query.working_dir.as_path(),
        );
        let found = mirrored_conversation(query, daemon_root);
        let Some(folder) = conversation_dir_name(harness, working_dir) else {
            return Ok(false);
        };
        if found.is_empty() {
            return Ok(false);
        }
        let here = self.embedded.transcript_locations(run_id, false);
        let claude_root = query
            .claude_root
            .clone()
            .unwrap_or_else(|| here.projects_root.clone());
        let into = here.stores.root_for(harness, &claude_root).join(folder);
        for (path, rel) in &found {
            let bytes = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
            let bytes = moved_conversation(harness, &bytes, working_dir);
            let dest = into.join(rel);
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("create {}", parent.display()))?;
            }
            std::fs::write(&dest, bytes).with_context(|| format!("write {}", dest.display()))?;
        }
        info!(
            "run {run_id}: conversation {} ({} file(s)) placed from the mirror under {}",
            query.session_id.as_deref().unwrap_or_default(),
            found.len(),
            into.display()
        );
        Ok(true)
    }

    /// What the Points de reprise of a Run set aside from `last` hold that no
    /// branch does ([`ProvidedRunner::work_set_aside`](super::ProvidedRunner::work_set_aside)).
    /// Blocking: git over the network.
    pub fn work_set_aside(
        &self,
        run_id: &str,
        query: &AsideQuery,
        last: &FormerRunner,
    ) -> Result<CloneState, String> {
        match self.provided(&last.id) {
            Some(provided) => provided.work_set_aside(run_id, query, last),
            None => Err(format!("no extension provides the Runner `{}`", last.id)),
        }
    }

    /// What the copy the Runner `last` keeps of a Run set aside holds that its
    /// remote does not ([`ProvidedRunner::clone_state`](super::ProvidedRunner::clone_state)).
    /// Blocking: the Runner's answer.
    pub fn copy_left_on(
        &self,
        run_id: &str,
        pushed: &[String],
        last: &RunnerId,
    ) -> Result<CloneState, String> {
        match self.provided(last) {
            Some(provided) => provided.clone_state(run_id, pushed),
            None => Err(format!("no extension provides the Runner `{last}`")),
        }
    }

    /// Delete the hidden refs of a Run from its remote, with its creator's
    /// credentials, through its provided Runner, or `last`, the provided Runner
    /// it was on before it was set aside or moved back to the embedded Runner.
    pub fn delete_resume_points(&self, run_id: &str, last: &FormerRunner) -> anyhow::Result<usize> {
        let provided = self
            .provided_for(run_id)
            .or_else(|| self.provided(&last.id));
        match provided {
            Some(provided) => provided.delete_resume_points(run_id, last),
            None => Ok(0),
        }
    }
}
