//! The install of one version a Source publishes.

use sha2::{Digest, Sha256};

use crate::installed::{is_reserved_id, Declared, ExtensionView};

use super::catalogue::{incompatibility, Instance, Published};
use super::error::MarketError;
use super::github::Token;
use super::service::Marketplace;
use super::view::InstallRequest;

impl Marketplace {
    // ---- the install -----------------------------------------------------------

    /// Install a version of an extension a Source publishes: the Administrator
    /// confirmed its Capabilities, the version fits, the downloads match the
    /// manifest, and what the executable declares matches the manifest.
    pub async fn install(&self, request: &InstallRequest) -> Result<ExtensionView, MarketError> {
        self.read_missing().await?;
        let (_, versions) = self.published(&request.source, &request.id)?;
        let published = versions
            .iter()
            .find(|p| p.manifest.version == request.version)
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
                capabilities: published.manifest.capabilities.clone(),
            });
        }
        let token = self.store()?.token(&request.source);
        let staging = self.supervisor.new_staging()?;
        let outcome = self
            .install_downloaded(request, published, token.as_ref(), &staging)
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
        staging: &std::path::Path,
    ) -> Result<ExtensionView, MarketError> {
        let declared = self.download_into(published, token, staging).await?;
        Ok(self
            .supervisor
            .install_release(
                staging.to_path_buf(),
                &request.source,
                &published.tag,
                &declared,
            )
            .await?)
    }

    /// Download the executable of this platform and the UI bundle of
    /// `published` into `staging`, each checked against the manifest; what the
    /// manifest announces the executable will declare is returned.
    pub(super) async fn download_into(
        &self,
        published: &Published,
        token: Option<&Token>,
        staging: &std::path::Path,
    ) -> Result<Declared, MarketError> {
        let manifest = &published.manifest;
        let target = self.target.expect("a compatible version has a platform");
        let executable = &manifest.executables[target];
        let (exe, ui) = tokio::try_join!(
            self.fetch_checked(published, &executable.asset, executable, token),
            self.fetch_checked(published, &manifest.ui.asset, &manifest.ui, token),
        )?;
        write_executable(&staging.join(crate::installed::EXECUTABLE_NAME), &exe)
            .map_err(|e| MarketError::Disk(format!("cannot write the executable: {e}")))?;
        std::fs::write(staging.join("ui.js"), ui)
            .map_err(|e| MarketError::Disk(format!("cannot write the UI bundle: {e}")))?;
        Ok(declared_of(manifest))
    }

    /// Download `asset_name` of the Release and check it is what the manifest
    /// announces: its digest, and its size when the manifest or the Release
    /// says it. Nothing is kept on a mismatch.
    async fn fetch_checked(
        &self,
        published: &Published,
        asset_name: &str,
        announced: &super::manifest::Announced,
        token: Option<&Token>,
    ) -> Result<Vec<u8>, MarketError> {
        let asset = published.assets.get(asset_name).ok_or_else(|| {
            MarketError::Mismatch(format!(
                "the Release {} does not carry `{asset_name}`, which its manifest announces",
                published.tag
            ))
        })?;
        let bytes = self.client.download(asset, token).await.map_err(|e| {
            MarketError::Source(format!("`{asset_name}` could not be downloaded: {e}"))
        })?;
        for size in [announced.size, Some(asset.size).filter(|s| *s > 0)]
            .into_iter()
            .flatten()
        {
            if bytes.len() as u64 != size {
                return Err(MarketError::Mismatch(format!(
                    "`{asset_name}` is {} bytes, the manifest announces {size}: nothing was installed",
                    bytes.len()
                )));
            }
        }
        let digest = hex(&Sha256::digest(&bytes));
        if !digest.eq_ignore_ascii_case(&announced.sha256) {
            return Err(MarketError::Mismatch(format!(
                "`{asset_name}` does not match the SHA-256 its manifest announces: nothing was installed"
            )));
        }
        Ok(bytes)
    }
}

/// What `manifest` announces the executable will declare at its handshake.
pub(super) fn declared_of(manifest: &super::manifest::ReleaseManifest) -> Declared {
    Declared {
        id: manifest.id.clone(),
        name: manifest.name.clone(),
        version: manifest.version.clone(),
        contract: manifest.contract.clone(),
        hooks: manifest.hooks.clone(),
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
