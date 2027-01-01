//! The Agents de support a daemon before the Runs de session held outside any
//! Run: closed at the first start that follows, and what it wrote in their
//! working folders removed. What the folder remembers of the Actor stays.

use std::path::Path;

use pdo_extension_api::{SessionKind, SessionRef};
use pdo_kernel::Actor;
use tracing::{info, warn};

use super::Support;
use crate::domain::names::{is_support_name, support_session_name_of};
use crate::domain::support::{
    support_instructions_import_path, support_instructions_path, support_record_path,
};

impl Support {
    /// Close each of them, known by its exact name, and tidy their folders:
    /// the last choice of each Actor stays, the next opening proposes it.
    /// Idempotent: once done there is none left, and a second start changes
    /// nothing. Blocking: it asks tmux and the disk.
    pub fn close_former(&self) {
        let operator = support_session_name_of(&Actor::LocalOperator);
        for name in self.sessions.tmux.list_pdo_sessions() {
            if !is_support_name(&name) {
                continue;
            }
            // Known by the ledger before it goes: its end is told.
            let session = SessionRef::new(&name, SessionKind::SupportAgent);
            let starter = (name == operator).then_some(Actor::LocalOperator);
            self.ledger.adopt(session, starter);
            self.sessions.tmux.kill(&name);
            self.remember(&name, |record| record.agent = None);
            info!("Closed support agent {name}, opened by an earlier version");
        }
        for entry in std::fs::read_dir(&self.root)
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = entry.file_name().to_string_lossy().into_owned();
            // A link is no folder of ours: `file_type` does not follow it.
            if is_support_name(&name) && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                if let Err(e) = tidy(&entry.path()) {
                    warn!("Support agent {name}: its former folder is not tidied: {e}");
                }
            }
        }
    }
}

/// Remove from `dir`, the working folder of a former agent, what PDO wrote
/// there: its instructions, its first question, its skills. Anything else is
/// its person's and stays; a folder left empty goes.
fn tidy(dir: &Path) -> std::io::Result<()> {
    for file in [
        support_instructions_path(dir),
        support_instructions_import_path(dir),
        dir.join("question.md"),
        // The primer of a still earlier version.
        dir.join("support-agent.md"),
    ] {
        remove_any(&file)?;
    }
    for holder in [".agents", ".claude"].map(|name| dir.join(name)) {
        // The agent worked here: a link in place of a folder of ours leads
        // elsewhere, and is not followed.
        if std::fs::symlink_metadata(&holder).is_ok_and(|meta| meta.is_dir()) {
            remove_any(&holder.join("skills"))?;
            // Kept when it holds something else.
            let _ = std::fs::remove_dir(&holder);
        }
    }
    if !support_record_path(dir).exists() {
        let _ = std::fs::remove_dir(dir);
    }
    Ok(())
}

/// Remove the file, the link (never its target) or the folder `path`; nothing
/// there is no error.
fn remove_any(path: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
        Err(_) => Ok(()),
    }
}
