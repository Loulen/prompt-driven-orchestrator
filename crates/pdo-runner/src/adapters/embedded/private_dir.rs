//! The Dossier privé of a Run on this Runner (CONTEXT.md, *Dossier privé du
//! Run*): made before each of its sessions, named in their environment,
//! removed with the Run.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{anyhow, bail};
use pdo_extension_api::RunnerPrivateDirs;
use tracing::warn;

use super::EmbeddedRunner;
use crate::adapters::private_dirs::OwnPrivateDirs;
use crate::application::sandboxes::Sandboxes;
use crate::domain::contract::private_dir::{RUN_PRIVATE_DIR, RUN_PRIVATE_DIR_ENV};

impl EmbeddedRunner {
    /// The folders this Runner makes itself, under its user's home: `None`
    /// without a home.
    pub(super) fn own_private_dirs(&self) -> Option<OwnPrivateDirs> {
        let home = self.host_home();
        (!home.as_os_str().is_empty())
            .then(|| OwnPrivateDirs::under(home.join(".pdo").join("private")))
    }

    pub(super) fn private_dirs(&self) -> Option<Arc<dyn RunnerPrivateDirs>> {
        self.options.private_dirs.clone().or_else(|| {
            self.own_private_dirs()
                .map(|own| Arc::new(own) as Arc<dyn RunnerPrivateDirs>)
        })
    }

    /// The Dossier privé of `run_id`, made if it is not there.
    pub(crate) fn private_dir(&self, run_id: &str) -> anyhow::Result<PathBuf> {
        let dirs = self.private_dirs().ok_or_else(|| {
            anyhow!("HOME is not set: the Run's private folder has nowhere to go")
        })?;
        let dir = unpanicked(|| dirs.create(run_id))?;
        if !dir.is_absolute() {
            bail!(
                "the Run's private folder must be an absolute path, not `{}`",
                dir.display()
            );
        }
        Ok(dir)
    }

    /// Remove the Dossier privé of `run_id`: done when there is none.
    pub(crate) fn drop_private_dir(&self, run_id: &str) -> anyhow::Result<()> {
        match self.private_dirs() {
            Some(dirs) => unpanicked(|| dirs.remove(run_id)),
            // Without a home, none was made.
            None => Ok(()),
        }
    }

    /// The Dossier privé of `run_id` still on the disk, when this Runner
    /// makes them itself.
    pub(super) fn private_dir_on_disk(&self, run_id: &str) -> Option<PathBuf> {
        if self.options.private_dirs.is_some() {
            return None;
        }
        self.own_private_dirs()?.left(run_id)
    }

    /// `env` as a session of `run_id` gets it: the Run's Dossier privé made,
    /// its path written where a value marks it, and named by
    /// [`RUN_PRIVATE_DIR_ENV`], which no extension overwrites.
    pub(super) fn private_env(
        &self,
        run_id: &str,
        env: &[(String, String)],
    ) -> anyhow::Result<Vec<(String, String)>> {
        let dir = self.private_dir(run_id)?;
        let dir = dir.to_str().ok_or_else(|| {
            anyhow!(
                "the Run's private folder {} is not a text path",
                dir.display()
            )
        })?;
        let mut resolved: Vec<(String, String)> = env
            .iter()
            .filter(|(name, _)| {
                let taken = name == RUN_PRIVATE_DIR_ENV;
                if taken {
                    warn!("an extension's variable `{name}` is the core's: not overwritten");
                }
                !taken
            })
            .map(|(name, value)| (name.clone(), value.replace(RUN_PRIVATE_DIR, dir)))
            .collect();
        resolved.push((RUN_PRIVATE_DIR_ENV.to_string(), dir.to_string()));
        Ok(resolved)
    }
}

/// What `step`, an extension's code maybe, answers: its panic is a refusal.
pub(super) fn unpanicked<T>(step: impl FnOnce() -> Result<T, String>) -> anyhow::Result<T> {
    catch_unwind(AssertUnwindSafe(step))
        .unwrap_or_else(|_| Err("the extension that keeps the private folders panicked".into()))
        .map_err(|reason| anyhow!(reason))
}

#[cfg(test)]
mod tests;
