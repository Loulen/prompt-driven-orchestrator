//! `FETCH_HEAD`, which dates the last successful fetch of a repository (#802,
//! ADR-0070 §1), and what keeps that date true while PDO fetches.
//!
//! git opens `FETCH_HEAD` for writing at the START of a fetch: until the fetch
//! ends, and after it when it reached no remote, the file is truncated and
//! freshly dated. A [`FetchAttempt`] covers both: while it lives,
//! [`last_fetch_at`] answers the date from before it, and it puts the file back
//! unless the fetch succeeded.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::SystemTime;

use super::repository::git_common_dir;

/// The `FETCH_HEAD` of `repo`, the same for all its worktrees however `repo` is
/// spelled; `None` when git reads no repository there.
pub(super) fn fetch_head_of(repo: &Path) -> Option<PathBuf> {
    let dir = git_common_dir(repo)?;
    Some(dir.canonicalize().unwrap_or(dir).join("FETCH_HEAD"))
}

/// The date each `FETCH_HEAD` a running fetch of PDO writes had before it.
fn running() -> MutexGuard<'static, HashMap<PathBuf, Option<String>>> {
    static RUNNING: OnceLock<Mutex<HashMap<PathBuf, Option<String>>>> = OnceLock::new();
    RUNNING
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|p| p.into_inner())
}

/// When this repo last fetched successfully, read off `FETCH_HEAD`'s mtime (#802).
///
/// Derived, never stored (ADR-0070 §1): git rewrites `FETCH_HEAD` on every successful
/// fetch, whoever ran it — a `git fetch` in a terminal dates the écart just as well as
/// one of ours, and a PDO-owned timestamp would claim otherwise.
///
/// An EMPTY `FETCH_HEAD` reads as "never" rather than "just now": a fetch that reached
/// no remote truncates the file to zero bytes and re-dates it, so its mtime dates a
/// FAILURE. Trusting it would print "fetched 2 s ago" over numbers nobody refreshed —
/// the precise lie this feature exists to remove. (A fetch of PDO's never shows it,
/// running or failed, see [`FetchAttempt`]; this guard covers the failed fetches run
/// outside PDO, from a terminal or an IDE.)
pub fn last_fetch_at(repo: &Path) -> Option<String> {
    let fetch_head = fetch_head_of(repo)?;
    // Held while the file is read: no fetch starts nor ends in between.
    let running = running();
    match running.get(&fetch_head) {
        Some(before) => before.clone(),
        None => date_of(&fetch_head),
    }
}

fn date_of(fetch_head: &Path) -> Option<String> {
    let meta = std::fs::metadata(fetch_head).ok()?;
    if meta.len() == 0 {
        return None;
    }
    Some(chrono::DateTime::<chrono::Utc>::from(meta.modified().ok()?).to_rfc3339())
}

/// A fetch about to run. Dropped, it puts `FETCH_HEAD` back exactly as it was,
/// unless the fetch [succeeded](Self::succeeded).
///
/// Restoring is not a mutation of the repo: it leaves the file byte- and
/// mtime-identical to before PDO asked. One attempt at a time per `FETCH_HEAD`: the
/// caller holds the lock of its fetches.
pub(super) struct FetchAttempt {
    fetch_head: PathBuf,
    /// `None` when the file did not exist at all (a repo that never fetched).
    before: Option<(Vec<u8>, SystemTime)>,
    succeeded: bool,
}

impl FetchAttempt {
    /// Called BEFORE git starts: once it has, the previous date is gone.
    pub(super) fn begin(repo: &Path) -> Option<Self> {
        let fetch_head = fetch_head_of(repo)?;
        let before = std::fs::metadata(&fetch_head)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|modified| Some((std::fs::read(&fetch_head).ok()?, modified)));
        running().insert(fetch_head.clone(), date_of(&fetch_head));
        Some(Self {
            fetch_head,
            before,
            succeeded: false,
        })
    }

    /// `FETCH_HEAD` stays as git wrote it.
    pub(super) fn succeeded(mut self) {
        self.succeeded = true;
    }

    /// Best-effort throughout: a repo we cannot write to is a reason to leave it
    /// alone, never a reason to fail a read-only fetch.
    fn restore(&self) {
        match &self.before {
            Some((bytes, modified)) => {
                if std::fs::write(&self.fetch_head, bytes).is_ok() {
                    if let Ok(file) = std::fs::File::options().write(true).open(&self.fetch_head) {
                        let _ = file.set_modified(*modified);
                    }
                }
            }
            // Nothing was there before; the failed attempt's empty husk is the only
            // trace, and `last_fetch_at` already reads it as "never".
            None => {
                let _ = std::fs::remove_file(&self.fetch_head);
            }
        }
    }
}

impl Drop for FetchAttempt {
    fn drop(&mut self) {
        if !self.succeeded {
            self.restore();
        }
        // Last: whoever reads the file from here on reads it whole.
        running().remove(&self.fetch_head);
    }
}
