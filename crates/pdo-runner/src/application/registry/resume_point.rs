//! The Point de reprise of a Run on a provided Runner (ADR-0133), routed to
//! the Runner the Run is on. A Run on the embedded Runner keeps none: its
//! work and its conversations are on the daemon's disk; one that came back
//! there from a lost Runner takes the last Point de reprise and conversation
//! that Runner left (CORE-528).

use std::path::Path;

use anyhow::Context;
use pdo_extension_api::RunnerId;
use pdo_harness::adapters::transcripts::{conversation_dir_name, moved_conversation};
use tracing::info;

use crate::application::sandboxes::mirrored_conversation;
use crate::domain::contract::ConversationQuery;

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
        last: Option<&RunnerId>,
    ) -> anyhow::Result<Option<String>> {
        if let Some(provided) = self.provided_for(run_id) {
            return provided.restore_resume_point(run_id, working_dir, refs);
        }
        match last.and_then(|id| self.provided(id)) {
            Some(provided) => provided.restore_resume_point_on_daemon(run_id, working_dir, refs),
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

    /// Delete the hidden refs of a Run from its remote, `repo` being the
    /// daemon's repository, through its provided Runner (its creator's
    /// credentials), or `last`, the provided Runner it was on before it moved
    /// back to the embedded Runner. Nothing for a Run never on one.
    pub fn delete_resume_points(
        &self,
        run_id: &str,
        repo: &Path,
        last: Option<&RunnerId>,
    ) -> anyhow::Result<usize> {
        let provided = self
            .provided_for(run_id)
            .or_else(|| last.and_then(|id| self.provided(id)));
        match provided {
            Some(provided) => provided.delete_resume_points(run_id, repo),
            None => Ok(0),
        }
    }
}
