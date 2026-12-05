//! The Marketplace: the Sources, what they publish, and the install of one
//! version. The HTTP layer (`http.rs`) and nothing else calls it.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use futures_util::future::join_all;
use sha2::{Digest, Sha256};

use crate::installed::{
    is_reserved_id, Declared, ExtensionKind, ExtensionSupervisor, ExtensionView,
};

use super::catalogue::{
    current_target, incompatibility, Catalogue, Instance, ManifestBytes, Published,
};
use super::error::MarketError;
use super::github::{GithubClient, ReadError, Release, Token};
use super::manifest::numbers;
use super::sources::{parse_repo, SourceRecord, SourceStore};
use super::view::{
    ExtensionListing, InstallRequest, InstalledView, MarketplaceView, ReadmeView, SiblingView,
    SourceAccess, SourceView, VersionView,
};

/// The largest manifest a Release may carry.
const LARGEST_MANIFEST: u64 = 1 << 20;

/// What the last read of a Source found.
struct Read {
    at: String,
    outcome: Result<Catalogue, ReadError>,
}

pub struct Marketplace {
    supervisor: Arc<ExtensionSupervisor>,
    client: GithubClient,
    store: OnceLock<SourceStore>,
    /// Serializes the gestures that change the list of Sources.
    changes: tokio::sync::Mutex<()>,
    reads: Mutex<BTreeMap<String, Arc<Read>>>,
    target: Option<&'static str>,
}

impl Marketplace {
    pub fn new(supervisor: Arc<ExtensionSupervisor>, client: GithubClient) -> Self {
        Self {
            supervisor,
            client,
            store: OnceLock::new(),
            changes: tokio::sync::Mutex::new(()),
            reads: Mutex::default(),
            target: current_target(),
        }
    }

    /// Know where the Sources are kept.
    pub fn boot(&self, root: PathBuf) {
        if self.store.set(SourceStore::new(root)).is_err() {
            tracing::warn!("the Marketplace was started twice; the second start is ignored");
        }
    }

    fn store(&self) -> Result<&SourceStore, MarketError> {
        self.store
            .get()
            .ok_or_else(|| MarketError::Disk("the daemon is not ready for Sources yet".into()))
    }

    fn reads(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, Arc<Read>>> {
        self.reads.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn read_of(&self, repo: &str) -> Option<Arc<Read>> {
        self.reads().get(repo).cloned()
    }

    // ---- the Sources -------------------------------------------------------

    /// The Sources, each read at least once (a Source never read is read now).
    pub async fn sources(&self) -> Result<Vec<SourceView>, MarketError> {
        self.read_missing().await?;
        let records = self.store()?.load();
        Ok(records.iter().map(|r| self.view_of(r)).collect())
    }

    fn view_of(&self, record: &SourceRecord) -> SourceView {
        let read = self.read_of(&record.repo);
        let (extension_count, last_read_at, error, problems) = match read.as_deref() {
            None => (0, None, None, Vec::new()),
            Some(Read { at, outcome: Ok(c) }) => (
                c.extensions.len() as u32,
                Some(at.clone()),
                None,
                c.problems.clone(),
            ),
            Some(Read {
                at,
                outcome: Err(e),
            }) => (0, Some(at.clone()), Some(e.to_string()), Vec::new()),
        };
        SourceView {
            repo: record.repo.clone(),
            access: if record.private {
                SourceAccess::Private
            } else {
                SourceAccess::Public
            },
            extension_count,
            last_read_at,
            error,
            problems,
        }
    }

    /// Add a Source: public, or private with `token`. It is read at once; a
    /// Source that cannot be read is still added, with its error shown.
    pub async fn add(&self, repo: &str, token: Option<&str>) -> Result<SourceView, MarketError> {
        let repo = parse_repo(repo).map_err(MarketError::Invalid)?;
        let token = match token {
            Some(raw) => Some(Token::new(raw).ok_or_else(|| {
                MarketError::Invalid("the token is empty: leave it out for a public Source".into())
            })?),
            None => None,
        };
        let record = {
            let _changing = self.changes.lock().await;
            let store = self.store()?;
            let mut records = store.load();
            if records.iter().any(|r| r.repo.eq_ignore_ascii_case(&repo)) {
                return Err(MarketError::AlreadyAdded(repo));
            }
            let record = SourceRecord {
                repo: repo.clone(),
                private: token.is_some(),
            };
            store
                .set_token(&repo, token.as_ref())
                .map_err(|e| MarketError::Disk(format!("cannot keep the token: {e}")))?;
            records.push(record.clone());
            store
                .save(&records)
                .map_err(|e| MarketError::Disk(format!("cannot keep the Source: {e}")))?;
            record
        };
        self.read(&record.repo).await;
        Ok(self.view_of(&record))
    }

    /// Remove a Source. The extensions installed from it keep running and say
    /// they have no Source.
    pub async fn remove(&self, repo: &str) -> Result<usize, MarketError> {
        let _changing = self.changes.lock().await;
        let store = self.store()?;
        let mut records = store.load();
        let before = records.len();
        records.retain(|r| r.repo != repo);
        if records.len() == before {
            return Err(MarketError::NotFound(format!("`{repo}` is not a Source")));
        }
        store
            .save(&records)
            .map_err(|e| MarketError::Disk(format!("cannot forget the Source: {e}")))?;
        store
            .set_token(repo, None)
            .map_err(|e| MarketError::Disk(format!("cannot forget the token: {e}")))?;
        self.reads().remove(repo);
        Ok(self.supervisor.detach_source(repo))
    }

    /// Replace the token of a Source (which becomes private), then read it again.
    pub async fn replace_token(&self, repo: &str, token: &str) -> Result<SourceView, MarketError> {
        let token = Token::new(token)
            .ok_or_else(|| MarketError::Invalid("the token is empty".to_string()))?;
        let record = {
            let _changing = self.changes.lock().await;
            let store = self.store()?;
            let mut records = store.load();
            let record = records
                .iter_mut()
                .find(|r| r.repo == repo)
                .ok_or_else(|| MarketError::NotFound(format!("`{repo}` is not a Source")))?;
            record.private = true;
            let record = record.clone();
            store
                .set_token(repo, Some(&token))
                .map_err(|e| MarketError::Disk(format!("cannot keep the token: {e}")))?;
            store
                .save(&records)
                .map_err(|e| MarketError::Disk(format!("cannot keep the Source: {e}")))?;
            record
        };
        self.read(repo).await;
        Ok(self.view_of(&record))
    }

    /// Read again one Source, or all of them.
    pub async fn refresh(&self, repo: Option<&str>) -> Result<Vec<SourceView>, MarketError> {
        let records = self.store()?.load();
        if let Some(repo) = repo {
            if !records.iter().any(|r| r.repo == repo) {
                return Err(MarketError::NotFound(format!("`{repo}` is not a Source")));
            }
        }
        let wanted: Vec<&SourceRecord> = records
            .iter()
            .filter(|r| repo.is_none_or(|repo| r.repo == repo))
            .collect();
        join_all(wanted.iter().map(|r| self.read(&r.repo))).await;
        Ok(wanted.into_iter().map(|r| self.view_of(r)).collect())
    }

    async fn read_missing(&self) -> Result<(), MarketError> {
        let records = self.store()?.load();
        let missing: Vec<&SourceRecord> = records
            .iter()
            .filter(|r| self.read_of(&r.repo).is_none())
            .collect();
        join_all(missing.iter().map(|r| self.read(&r.repo))).await;
        Ok(())
    }

    /// Read `repo`'s Releases and keep what they publish. A failure is kept as
    /// the Source's error; it touches no other Source.
    async fn read(&self, repo: &str) {
        let token = self.store.get().and_then(|s| s.token(repo));
        let outcome = self.read_releases(repo, token.as_ref()).await;
        if let Err(e) = &outcome {
            tracing::warn!("extension Source `{repo}` cannot be read: {e}");
        }
        let read = Arc::new(Read {
            at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            outcome,
        });
        // Removed while it was read: nothing to keep.
        let still_there = self
            .store
            .get()
            .is_some_and(|s| s.load().iter().any(|r| r.repo == repo));
        if still_there {
            self.reads().insert(repo.to_string(), read);
        }
    }

    async fn read_releases(
        &self,
        repo: &str,
        token: Option<&Token>,
    ) -> Result<Catalogue, ReadError> {
        let releases = self.client.releases(repo, token).await?;
        let read_manifests = releases.into_iter().map(|release| async move {
            let manifests = self.manifests_of(&release, token).await;
            (release, manifests)
        });
        let releases = join_all(read_manifests).await;
        Ok(Catalogue::assemble(&releases))
    }

    async fn manifests_of(&self, release: &Release, token: Option<&Token>) -> ManifestBytes {
        let manifests = release
            .assets
            .iter()
            .filter(|a| a.name.ends_with(".manifest.json"));
        join_all(manifests.map(|asset| async move {
            let bytes = if asset.size > LARGEST_MANIFEST {
                Err("it is too large to be a manifest".to_string())
            } else {
                self.client
                    .download(asset, token)
                    .await
                    .map_err(|e| format!("`{}` could not be read: {e}", asset.name))
            };
            (asset.name.clone(), bytes)
        }))
        .await
    }

    // ---- what the Sources publish -------------------------------------------

    /// Everything the Sources that read fine publish.
    pub async fn listing(&self) -> Result<MarketplaceView, MarketError> {
        self.read_missing().await?;
        let installed = self.supervisor.list();
        let is_compiled = |id: &str| self.supervisor.is_compiled(id);
        let instance = Instance {
            target: self.target,
            is_compiled: &is_compiled,
            is_reserved: &is_reserved_id,
        };
        let mut extensions = Vec::new();
        for record in self.store()?.load() {
            let Some(read) = self.read_of(&record.repo) else {
                continue;
            };
            let Ok(catalogue) = &read.outcome else {
                continue;
            };
            for (id, versions) in &catalogue.extensions {
                extensions.push(listing_of(
                    &record.repo,
                    id,
                    versions,
                    catalogue,
                    &instance,
                    &installed,
                ));
            }
        }
        extensions.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.source.cmp(&b.source))
        });
        Ok(MarketplaceView { extensions })
    }

    fn published(&self, repo: &str, id: &str) -> Result<(Arc<Read>, Vec<Published>), MarketError> {
        let read = self
            .read_of(repo)
            .ok_or_else(|| MarketError::NotFound(format!("`{repo}` is not a Source")))?;
        let versions = match &read.outcome {
            Ok(catalogue) => catalogue.extensions.get(id).cloned(),
            Err(e) => return Err(MarketError::Source(e.to_string())),
        };
        let versions = versions.ok_or_else(|| {
            MarketError::NotFound(format!("`{repo}` publishes no extension `{id}`"))
        })?;
        Ok((read, versions))
    }

    /// The README of `id` in `repo`'s newest Release: its own file, else the
    /// repository's.
    pub async fn readme(&self, repo: &str, id: &str) -> Result<ReadmeView, MarketError> {
        self.read_missing().await?;
        let (read, versions) = self.published(repo, id)?;
        let published = match &read.outcome {
            Ok(c) => c.extensions.len() as u32,
            Err(_) => 0,
        };
        let newest = &versions[0];
        let token = self.store()?.token(repo);
        let path = newest
            .manifest
            .readme
            .clone()
            .unwrap_or_else(|| format!("extensions/{id}/README.md"));
        let source = |e: ReadError| MarketError::Source(e.to_string());
        if let Some(markdown) = self
            .client
            .file(repo, &path, &newest.tag, token.as_ref())
            .await
            .map_err(source)?
        {
            return Ok(ReadmeView {
                markdown,
                own: true,
                published,
            });
        }
        match self
            .client
            .repository_readme(repo, &newest.tag, token.as_ref())
            .await
            .map_err(source)?
        {
            // A repository that publishes one extension is that extension's.
            Some(markdown) => Ok(ReadmeView {
                markdown,
                own: published <= 1,
                published,
            }),
            None => Err(MarketError::NotFound(format!("`{id}` has no README"))),
        }
    }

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
        let declared = Declared {
            id: manifest.id.clone(),
            name: manifest.name.clone(),
            version: manifest.version.clone(),
            contract: manifest.contract.clone(),
            hooks: manifest.hooks.clone(),
        };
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

fn listing_of(
    repo: &str,
    id: &str,
    versions: &[Published],
    catalogue: &Catalogue,
    instance: &Instance,
    installed: &[ExtensionView],
) -> ExtensionListing {
    let newest = &versions[0].manifest;
    let views: Vec<VersionView> = versions
        .iter()
        .map(|p| {
            let problem = incompatibility(p, instance);
            VersionView {
                version: p.manifest.version.clone(),
                tag: p.tag.clone(),
                published_at: p.published_at.clone(),
                contract: p.manifest.contract.clone(),
                compatible: problem.is_none(),
                incompatibility: problem,
                capabilities: p.manifest.capabilities.clone(),
                hooks: p.manifest.hooks.clone(),
            }
        })
        .collect();
    let installed = installed
        .iter()
        .find(|e| e.kind == ExtensionKind::Installed && e.id == id)
        .map(|e| InstalledView {
            version: e.version.clone(),
            state: e.state,
            update_available: views
                .iter()
                .find(|v| v.compatible)
                .filter(|v| numbers(&v.version) > numbers(&e.version))
                .map(|v| v.version.clone()),
        });
    ExtensionListing {
        id: id.to_string(),
        name: newest.name.clone(),
        description: newest.description.clone(),
        source: repo.to_string(),
        versions: views,
        readme: newest.readme.clone(),
        siblings: catalogue
            .extensions
            .iter()
            .filter(|(other, _)| other.as_str() != id)
            .map(|(other, versions)| SiblingView {
                id: other.clone(),
                name: versions[0].manifest.name.clone(),
            })
            .collect(),
        installed,
    }
}
