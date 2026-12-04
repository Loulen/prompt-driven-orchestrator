//! The Runner's Dépôts de référence (CORE-443, ADR draft-le-runner-garde-un-depot-de-reference-par-depot):
//! one bare repository per `origin`, under `<root>/.reference/`, from which a
//! Run's clone is made locally instead of downloaded whole.
//!
//! Serving one, under its lock:
//!
//! 1. the access to the `origin` is checked with the **Run's** credentials
//!    (`git ls-remote`): refused, nothing is served and the clone fails as
//!    any clone the `origin` refuses;
//! 2. the Dépôt de référence is created (`git init --bare`) or updated by an
//!    incremental `fetch` of the `origin`'s branches and tags, with the Run's
//!    credentials, which it never stores;
//! 3. the Run's repository is cloned from it locally (`git clone` of a local
//!    path: its objects are hard links, the clone owes it nothing once made),
//!    its `origin` set back to the real one.
//!
//! A Dépôt de référence that fails any step after the access check is taken
//! for damaged: removed, and the whole is made again once from nothing. One
//! unused for longer than the setting's age is removed, and the least
//! recently used go while their total exceeds its size
//! ([`ReferenceStore::sweep`]); one in use (locked) never is, and a Run
//! already cloned loses nothing (its objects are its own). Off, the store
//! removes the whole directory and serves nothing.

use std::fs::TryLockError;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use anyhow::Context;
use pdo_extension_api::ReferenceRepos;
use tracing::{info, warn};

mod naming;
mod serve;

pub(crate) use naming::{describe, key_of, redact};
use serve::{open_lock, serve_locked, sound};

/// The directory of the Dépôts de référence, under the Runner's root.
pub(crate) const REFERENCE_DIR: &str = ".reference";

/// The file whose modification time says when a Dépôt de référence served
/// last.
const LAST_USED: &str = "pdo-last-used";

/// The tag of a directory that holds a cache (bford.info/cachedir): what
/// backup and cleanup tools recognize.
const CACHEDIR_TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55\n\
# This file is a cache directory tag created by pdo runner: its Dépôts de référence.\n";

/// What serving a clone did with its Dépôt de référence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Served {
    /// There was none: created, the `origin` downloaded whole.
    Created,
    /// It was there: updated by an incremental fetch.
    Fetched,
    /// It was there but damaged: removed and created again.
    Recreated,
}

impl Served {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Served::Created => "created",
            Served::Fetched => "fetched",
            Served::Recreated => "recreated",
        }
    }
}

/// The Runner's Dépôts de référence.
#[derive(Debug)]
pub(crate) struct ReferenceStore {
    dir: PathBuf,
    setting: ReferenceRepos,
    /// A sweep runs: another one waits for the next tick.
    sweeping: AtomicBool,
}

impl ReferenceStore {
    /// The store under `root`. Off, what an earlier setting left there is
    /// removed: no Dépôt de référence stays on a Runner « sans partage ».
    pub(crate) fn new(root: &Path, setting: ReferenceRepos) -> Self {
        let dir = root.join(REFERENCE_DIR);
        if !setting.enabled && dir.exists() {
            match std::fs::remove_dir_all(&dir) {
                Ok(()) => info!("reference repositories off: {} removed", dir.display()),
                Err(e) => warn!("cannot remove {}: {e}", dir.display()),
            }
        }
        Self {
            dir,
            setting,
            sweeping: AtomicBool::new(false),
        }
    }

    pub(crate) fn enabled(&self) -> bool {
        self.setting.enabled
    }

    /// Where the Dépôt de référence of `url` is, and its lock.
    fn paths(&self, url: &str) -> (String, PathBuf, PathBuf) {
        let key = key_of(url);
        let repo = self.dir.join(format!("{key}.git"));
        let lock = self.dir.join(format!("{key}.lock"));
        (key, repo, lock)
    }

    /// Clone `url` at `dest` (no checkout, its `origin` the real one) through
    /// its Dépôt de référence, then `finish` the clone (check its branch or
    /// commit out), the lock released. `env` holds the Run's credentials:
    /// the access check and the fetch use them. A failure leaves nothing at
    /// `dest`, and a Dépôt de référence that is sound where it was.
    pub(crate) fn clone_through(
        &self,
        url: &str,
        dest: &Path,
        env: &[(String, String)],
        finish: &dyn Fn(&Path) -> anyhow::Result<()>,
    ) -> anyhow::Result<Served> {
        self.prepare_dir()?;
        let (key, repo, lock) = self.paths(url);
        let mut served = serve_locked(&repo, &lock, url, dest, env, false)?;
        if let Err(e) = finish(dest) {
            // A branch or a pin the `origin` lacks fails the same way from
            // any clone; only a clone missing objects owes it to a damaged
            // Dépôt de référence.
            if sound(dest) {
                let _ = std::fs::remove_dir_all(dest);
                return Err(e);
            }
            warn!(
                "the clone from the reference repository {} lacks objects ({e:#}): it is made again",
                repo.display()
            );
            let _ = std::fs::remove_dir_all(dest);
            serve_locked(&repo, &lock, url, dest, env, true)?;
            if let Err(e) = finish(dest) {
                let _ = std::fs::remove_dir_all(dest);
                return Err(e);
            }
            served = Served::Recreated;
        }
        self.sweep_keeping(Some(&key), SystemTime::now());
        Ok(served)
    }

    /// Remove the Dépôts de référence unused for longer than the setting's
    /// age, then the least recently used while their total exceeds its size.
    /// One in use is left.
    pub(crate) fn sweep(&self, now: SystemTime) {
        self.sweep_keeping(None, now);
    }

    fn sweep_keeping(&self, keep: Option<&str>, now: SystemTime) {
        if !self.setting.enabled || self.sweeping.swap(true, Ordering::AcqRel) {
            return;
        }
        self.sweep_now(keep, now);
        self.sweeping.store(false, Ordering::Release);
    }

    fn sweep_now(&self, keep: Option<&str>, now: SystemTime) {
        let mut repos: Vec<Kept> = kept(&self.dir)
            .into_iter()
            .filter(|k| Some(k.key.as_str()) != keep)
            .collect();
        repos.sort_by_key(|k| k.last_used);
        let mut left = Vec::new();
        for k in repos {
            let idle = now.duration_since(k.last_used).unwrap_or_default();
            if idle > self.setting.max_age && self.remove_unless_used(&k, "unused for too long") {
                continue;
            }
            left.push(k);
        }
        let mut total: u64 = left.iter().map(|k| k.bytes).sum::<u64>()
            + keep.map_or(0, |key| size_of(&self.dir.join(format!("{key}.git"))));
        for k in left {
            if total <= self.setting.max_bytes {
                break;
            }
            if self.remove_unless_used(&k, "over the size bound") {
                total = total.saturating_sub(k.bytes);
            }
        }
    }

    /// Remove `k` unless a clone holds its lock. Whether it went.
    fn remove_unless_used(&self, k: &Kept, why: &str) -> bool {
        let lock_path = self.dir.join(format!("{}.lock", k.key));
        let Ok(lock) = open_lock(&lock_path) else {
            return false;
        };
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return false,
            Err(TryLockError::Error(e)) => {
                warn!("cannot lock {}: {e}", lock_path.display());
                return false;
            }
        }
        match std::fs::remove_dir_all(&k.repo) {
            Ok(()) => {
                info!("reference repository {} removed: {why}", k.repo.display());
                true
            }
            Err(e) => {
                warn!("cannot remove {}: {e}", k.repo.display());
                false
            }
        }
    }

    /// How often the Runner sweeps on its own: half the age, between a
    /// second and an hour.
    pub(crate) fn sweep_period(&self) -> Duration {
        (self.setting.max_age / 2).clamp(Duration::from_secs(1), Duration::from_secs(3600))
    }

    fn prepare_dir(&self) -> anyhow::Result<()> {
        std::fs::create_dir_all(&self.dir)
            .with_context(|| format!("create {}", self.dir.display()))?;
        let tag = self.dir.join("CACHEDIR.TAG");
        if !tag.exists() {
            let _ = std::fs::write(tag, CACHEDIR_TAG);
        }
        Ok(())
    }
}

/// One Dépôt de référence on disk.
#[derive(Debug)]
struct Kept {
    key: String,
    repo: PathBuf,
    last_used: SystemTime,
    bytes: u64,
}

fn kept(dir: &Path) -> Vec<Kept> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let repo = entry.path();
            let key = repo
                .file_name()?
                .to_str()?
                .strip_suffix(".git")?
                .to_string();
            if !repo.is_dir() {
                return None;
            }
            let last_used = std::fs::metadata(repo.join(LAST_USED))
                .or_else(|_| std::fs::metadata(&repo))
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            let bytes = size_of(&repo);
            Some(Kept {
                key,
                repo,
                last_used,
                bytes,
            })
        })
        .collect()
}

/// The bytes of the files under `dir`, links not followed.
fn size_of(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| match entry.metadata() {
            Ok(m) if m.is_dir() => size_of(&entry.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

#[cfg(test)]
mod tests;
