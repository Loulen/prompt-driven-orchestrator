//! The Secrets confiés of the Runs on this Runner, in their Dossier privé:
//! its own files, or an extension's when it keeps the folders.

use anyhow::{anyhow, bail};
use pdo_workspace::domain::declared_env::secret_name_refusal;

use super::private_dir::unpanicked;
use super::EmbeddedRunner;
use crate::application::secrets::Secrets;
use crate::domain::contract::SecretValue;

impl Secrets for EmbeddedRunner {
    fn put_secret(&self, run_id: &str, name: &str, value: &SecretValue) -> anyhow::Result<()> {
        // It names a file: nothing but a variable's name reaches the disk.
        if let Some(refusal) = secret_name_refusal(name) {
            bail!(refusal);
        }
        let dirs = self
            .private_dirs()
            .ok_or_else(|| anyhow!("HOME is not set: the Run's secrets have nowhere to go"))?;
        unpanicked(|| dirs.put_secret(run_id, name, value.expose()))
    }

    fn secret_names(&self, run_id: &str) -> anyhow::Result<Vec<String>> {
        let Some(dirs) = self.private_dirs() else {
            return Ok(Vec::new());
        };
        let mut names = unpanicked(|| dirs.secret_names(run_id))?;
        names.sort();
        Ok(names)
    }

    fn remove_secrets(&self, run_id: &str) -> anyhow::Result<()> {
        match self.private_dirs() {
            Some(dirs) => unpanicked(|| dirs.remove_secrets(run_id)),
            None => Ok(()),
        }
    }

    fn secrets_kept(&self, run_id: &str) -> anyhow::Result<Vec<(String, SecretValue)>> {
        match self.own_private_dirs() {
            Some(own) if self.options.private_dirs.is_none() => {
                own.secrets(run_id).map_err(|reason| anyhow!(reason))
            }
            _ => Ok(Vec::new()),
        }
    }
}
