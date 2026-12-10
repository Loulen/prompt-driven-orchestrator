//! The Point de reprise of a Run on a provided Runner (ADR-0133), routed to
//! the Runner the Run is on. A Run on the embedded Runner has none: its work
//! and its conversations are on the daemon's disk.

use std::path::Path;

use pdo_extension_api::RunnerId;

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
    /// on the Run's provided Runner: the commit restored, `None` on the
    /// embedded Runner or when none applies.
    pub fn restore_resume_point(
        &self,
        run_id: &str,
        working_dir: &Path,
        refs: &[String],
    ) -> anyhow::Result<Option<String>> {
        match self.provided_for(run_id) {
            Some(provided) => provided.restore_resume_point(run_id, working_dir, refs),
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
