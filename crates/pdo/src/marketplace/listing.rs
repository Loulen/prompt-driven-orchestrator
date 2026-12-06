//! What the Sources publish: the listing, the READMEs.

use std::sync::Arc;

use crate::installed::{is_reserved_id, ExtensionKind, ExtensionView};

use super::catalogue::{incompatibility, Catalogue, Instance, Published};
use super::error::MarketError;
use super::github::ReadError;
use super::manifest::numbers;
use super::service::{Marketplace, Read};
use super::view::{
    ExtensionListing, InstalledView, MarketplaceView, ReadmeView, SiblingView, VersionView,
};

impl Marketplace {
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
                let mut listing =
                    listing_of(&record.repo, id, versions, catalogue, &instance, &installed);
                self.decorate(&mut listing);
                extensions.push(listing);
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

    /// What only this instance knows of a listing: the versions it holds, a
    /// change in progress, the data a removed extension left.
    fn decorate(&self, listing: &mut ExtensionListing) {
        match &mut listing.installed {
            Some(installed) => {
                installed.updating = self.updating().get(&listing.id).cloned();
                let on_disk = self.supervisor.versions_on_disk(&listing.id);
                for version in &mut listing.versions {
                    version.on_disk = on_disk.contains(&version.version);
                }
            }
            None => listing.kept_data = self.supervisor.kept_data(&listing.id),
        }
    }

    pub(super) fn published(
        &self,
        repo: &str,
        id: &str,
    ) -> Result<(Arc<Read>, Vec<Published>), MarketError> {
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
            let folder = path.rsplit_once('/').map_or("", |(dir, _)| dir).to_string();
            return Ok(ReadmeView {
                markdown,
                own: true,
                published,
                tag: newest.tag.clone(),
                folder,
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
                tag: newest.tag.clone(),
                folder: String::new(),
            }),
            None => Err(MarketError::NotFound(format!("`{id}` has no README"))),
        }
    }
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
                on_disk: false,
            }
        })
        .collect();
    let installed = installed
        .iter()
        .find(|e| e.kind == ExtensionKind::Installed && e.id == id)
        .map(|e| InstalledView {
            version: e.version.clone(),
            state: e.state,
            answers_rights: e.answers_rights,
            updating: None,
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
        kept_data: None,
    }
}
