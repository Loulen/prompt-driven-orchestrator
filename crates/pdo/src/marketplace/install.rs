//! The install of one version a Source publishes.

use sha2::{Digest, Sha256};

use crate::installed::{is_reserved_id, Declared, ExtensionView};

use super::catalogue::{incompatibility, Instance, Published};
use super::client::{ReadError, Token};
use super::error::MarketError;
use super::index::{check_address, File};
use super::service::Marketplace;
use super::view::InstallRequest;

impl Marketplace {
    // ---- the install -----------------------------------------------------------

    /// Install a version of an extension a Source publishes: the Administrator
    /// confirmed its Capabilities, the version fits, the downloads match the
    /// index, and what the executable declares matches the index.
    pub async fn install(&self, request: &InstallRequest) -> Result<ExtensionView, MarketError> {
        self.read_missing().await?;
        let (_, versions) = self.published(&request.source, &request.id)?;
        let published = versions
            .iter()
            .find(|p| p.version == request.version)
            .ok_or_else(|| {
                MarketError::NotFound(format!(
                    "`{}` publishes no version {} of `{}`",
                    request.source, request.version, request.id
                ))
            })?;
        let problem = {
            let is_compiled = |id: &str| self.supervisor.is_compiled(id);
            let instance = Instance {
                target: self.target,
                is_compiled: &is_compiled,
                is_reserved: &is_reserved_id,
            };
            incompatibility(published, &instance)
        };
        if let Some(problem) = problem {
            return Err(MarketError::Incompatible(problem.reason));
        }
        if !request.confirmed {
            return Err(MarketError::ConfirmationRequired {
                id: request.id.clone(),
                capabilities: published.declared_lines(),
            });
        }
        let (token, hosts) = self.access_to(&request.source)?;
        let staging = self.supervisor.new_staging()?;
        let outcome = self
            .install_downloaded(request, published, token.as_ref(), &hosts, &staging)
            .await;
        if outcome.is_err() {
            let _ = std::fs::remove_dir_all(&staging);
        }
        outcome
    }

    async fn install_downloaded(
        &self,
        request: &InstallRequest,
        published: &Published,
        token: Option<&Token>,
        hosts: &[reqwest::Url],
        staging: &std::path::Path,
    ) -> Result<ExtensionView, MarketError> {
        let declared = self.download_into(published, token, hosts, staging).await?;
        Ok(self
            .supervisor
            .install_release(
                staging.to_path_buf(),
                &request.source,
                &published.version,
                &declared,
            )
            .await?)
    }

    /// Download the executable of this platform and the UI bundle of
    /// `published` into `staging`, each checked against the index; what the
    /// index announces the executable will declare is returned. The token goes
    /// to the hosts `hosts` names and to no other.
    pub(super) async fn download_into(
        &self,
        published: &Published,
        token: Option<&Token>,
        hosts: &[reqwest::Url],
        staging: &std::path::Path,
    ) -> Result<Declared, MarketError> {
        let target = self.target.expect("a compatible version has a platform");
        let executable = &published.executables[target];
        let (exe, ui) = tokio::try_join!(
            self.fetch_checked(executable, token, hosts),
            self.fetch_checked(&published.ui, token, hosts),
        )?;
        write_executable(&staging.join(crate::installed::EXECUTABLE_NAME), &exe)
            .map_err(|e| MarketError::Disk(format!("cannot write the executable: {e}")))?;
        std::fs::write(staging.join("ui.js"), ui)
            .map_err(|e| MarketError::Disk(format!("cannot write the UI bundle: {e}")))?;
        Ok(declared_of(published))
    }

    /// Download `file` and check it is what the index announces: its size and
    /// its digest. Nothing is kept on a mismatch.
    async fn fetch_checked(
        &self,
        file: &File,
        token: Option<&Token>,
        hosts: &[reqwest::Url],
    ) -> Result<Vec<u8>, MarketError> {
        let url = check_address(&file.url, "a file").map_err(MarketError::Source)?;
        let bytes = self
            .client
            .file(&url, token, hosts, Some(file.size))
            .await
            .map_err(|e: ReadError| {
                MarketError::Source(format!("`{}` could not be downloaded: {e}", file.url))
            })?;
        if bytes.len() as u64 != file.size {
            return Err(MarketError::Mismatch(format!(
                "`{}` is {} bytes, the index announces {}: nothing was installed",
                file.url,
                bytes.len(),
                file.size
            )));
        }
        let digest = hex(&Sha256::digest(&bytes));
        if !digest.eq_ignore_ascii_case(&file.sha256) {
            return Err(MarketError::Mismatch(format!(
                "`{}` does not match the SHA-256 the index announces: nothing was installed",
                file.url
            )));
        }
        Ok(bytes)
    }
}

/// What `published` announces the executable will declare at its handshake.
pub(super) fn declared_of(published: &Published) -> Declared {
    Declared {
        id: published.id.clone(),
        name: published.name.clone(),
        version: published.version.clone(),
        contract: published.contract.clone(),
        hooks: published.hooks.clone(),
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn write_executable(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}
