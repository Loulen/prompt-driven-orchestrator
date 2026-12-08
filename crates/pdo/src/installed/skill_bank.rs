//! The Banque de skills, as the supervisor sees it: the skills an installed
//! extension brings land there when it starts, like a compiled extension's at
//! the daemon's start, and leave with its removal.

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;

use pdo_kernel::extension_host::{NoExtensions, ProvidedSkills};
use pdo_skill::domain::extension_skill::ExtensionSkillSeed;
use pdo_skill::domain::seed::SeedOutcome;
use pdo_skill::domain::skill::ProvidedBy;
use tracing::{error, info, warn};

use crate::contexts::skill::skills;

type Done<'a> = Pin<Box<dyn Future<Output = ()> + Send + 'a>>;

/// Where the skills of an installed extension are put and taken from.
pub trait SkillBank: Send + Sync {
    /// Seed what `provided` brings, and remove what its extension seeded
    /// before and no longer brings. Logged, never fatal.
    fn seed(&self, provided: ProvidedSkills) -> Done<'_>;

    /// Remove every skill the extension `extension` seeded.
    fn withdraw<'a>(&'a self, extension: &'a str) -> Done<'a>;
}

/// The bank of the daemon's database.
pub struct SqliteSkillBank {
    db: sqlx::SqlitePool,
    repo_root: PathBuf,
}

impl SqliteSkillBank {
    pub fn new(db: sqlx::SqlitePool, repo_root: PathBuf) -> Arc<Self> {
        Arc::new(Self { db, repo_root })
    }

    fn skills(&self) -> Arc<pdo_skill::Skills> {
        skills(&self.db, &self.repo_root, Arc::new(NoExtensions))
    }
}

impl SkillBank for SqliteSkillBank {
    fn seed(&self, provided: ProvidedSkills) -> Done<'_> {
        Box::pin(async move { seed_provided(&self.skills(), provided).await })
    }

    fn withdraw<'a>(&'a self, extension: &'a str) -> Done<'a> {
        Box::pin(async move {
            match self.skills().seed_extension(extension, &[]).await {
                Ok(outcomes) => {
                    for (id, outcome) in &outcomes {
                        info!("skill `{id}` of extension `{extension}`: {outcome:?}");
                    }
                }
                Err(e) => error!("skills of extension `{extension}` failed to leave: {e}"),
            }
        })
    }
}

/// #33: the skills one extension provides land like PDO's own, rewritten when
/// the extension's version or their content changes. Logged, never fatal.
pub(crate) async fn seed_provided(seeding: &pdo_skill::Skills, provided: ProvidedSkills) {
    let manifest = &provided.manifest;
    let seeds: Vec<ExtensionSkillSeed> = provided
        .skills
        .iter()
        .cloned()
        .map(|skill| ExtensionSkillSeed {
            extension: ProvidedBy {
                id: manifest.id.clone(),
                version: manifest.version.clone(),
            },
            extension_name: manifest.name.clone(),
            name: skill.name,
            skill_md: skill.skill_md,
            files: skill
                .files
                .into_iter()
                .map(|file| (file.path, file.content))
                .collect(),
        })
        .collect();
    match seeding.seed_extension(&manifest.id, &seeds).await {
        Ok(outcomes) => {
            for (id, outcome) in &outcomes {
                match outcome {
                    SeedOutcome::Skipped { reason } => {
                        warn!(
                            "skill `{id}` of extension `{}` skipped: {reason}",
                            manifest.id
                        )
                    }
                    _ => info!("skill `{id}` of extension `{}`: {outcome:?}", manifest.id),
                }
            }
        }
        Err(error) => error!("skills of extension `{}` failed: {error}", manifest.id),
    }
}
