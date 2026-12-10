//! The shared pipelines of the instance as the run context reaches them: a
//! Run's overwrite, the version a new Run launches, the import of the setup
//! pipeline (CORE-521).

use std::collections::HashMap;

use pdo_kernel::authorization::Denied;
use pdo_kernel::Actor;

use super::BoxFuture;

/// The shared pipelines of the instance, as a Run's overwrite reaches them
/// (the pipeline context's registry, ADR-0085): the run context never writes
/// the shared pipeline's files itself.
pub trait SourcePipelines: Send + Sync {
    /// Whether the shared pipeline `id` still exists.
    fn exists(&self, id: &str) -> bool;
    /// The id of a shared pipeline whose name is `name`, when one is.
    fn named(&self, name: &str) -> Option<String>;
    /// The fingerprint of `id` as it is now (its YAML and its prompts); `None`
    /// when it cannot be read.
    fn fingerprint(&self, id: &str) -> Option<String>;
    /// Replace `id` by `yaml` and `prompts`, the orphan prompts removed, and
    /// announce `pipeline_changed`. Asks `pipeline` × `update` for `actor`.
    fn overwrite<'a>(
        &'a self,
        actor: &'a Actor,
        id: &'a str,
        yaml: &'a str,
        prompts: &'a HashMap<String, String>,
    ) -> BoxFuture<'a, Result<(), OverwriteRefusal>>;
    /// The last version of `id` (ADR-0088): the file a new Run reads, and
    /// the version it retains. `None` when the registry does not hold `id`.
    fn last_version<'a>(
        &'a self,
        id: &'a str,
    ) -> BoxFuture<'a, Option<pdo_pipeline::domain::version::PipelineVersionRef>>;
    /// Import the portable `document` as a new shared pipeline, a test
    /// pipeline as every import, and answer its id. Asks `pipeline` ×
    /// `create` in the Projets `projects` for `actor` (CORE-521).
    fn import<'a>(
        &'a self,
        actor: &'a Actor,
        document: &'a str,
        projects: &'a [String],
    ) -> BoxFuture<'a, Result<String, ImportRefusal>>;
}

/// Why a document was not imported as a shared pipeline.
#[derive(Debug, Clone)]
pub enum ImportRefusal {
    /// An extension refused `pipeline` × `create`.
    Denied(Denied),
    /// The document does not import, or the write failed, in those words.
    Failed(String),
}

/// Why the shared pipeline was not overwritten.
#[derive(Debug, Clone)]
pub enum OverwriteRefusal {
    /// An extension refused `pipeline` × `update`.
    Denied(Denied),
    /// The shared pipeline no longer exists (renamed or deleted).
    NotFound,
    /// The snapshot does not parse, or the write failed, in those words.
    Failed(String),
}
