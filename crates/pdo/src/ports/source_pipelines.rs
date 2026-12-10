//! The shared pipelines a Run's snapshot overwrites: the run context's
//! `SourcePipelines` port, over the pipeline context's registry (wired after
//! the Runs, ADR-0085), and the version a new Run launches (ADR-0088).

use std::collections::HashMap;

use pdo_kernel::Actor;
use pdo_pipeline::application::PipelineError;
use pdo_pipeline::domain::version::PipelineVersionRef;
use pdo_pipeline::Pipelines;
use pdo_run::application::ports::{BoxFuture, ImportRefusal, OverwriteRefusal, SourcePipelines};

use super::Late;

/// The registry of the pipeline context.
pub(crate) struct RegistryPipelines(pub(crate) Late<Pipelines>);

impl SourcePipelines for RegistryPipelines {
    fn exists(&self, id: &str) -> bool {
        self.0
            .get()
            .map(|pipelines| pipelines.fingerprint(id).is_some())
            .unwrap_or(false)
    }

    fn named(&self, name: &str) -> Option<String> {
        let pipelines = self.0.get().ok()?.list().ok()?;
        pipelines
            .into_iter()
            .find(|pipeline| pipeline.name == name)
            .map(|pipeline| pipeline.id)
    }

    fn fingerprint(&self, id: &str) -> Option<String> {
        self.0.get().ok()?.fingerprint(id)
    }

    fn overwrite<'a>(
        &'a self,
        actor: &'a Actor,
        id: &'a str,
        yaml: &'a str,
        prompts: &'a HashMap<String, String>,
    ) -> BoxFuture<'a, Result<(), OverwriteRefusal>> {
        Box::pin(async move {
            let pipelines = self.0.get().map_err(OverwriteRefusal::Failed)?;
            pipelines
                .overwrite(actor, id, yaml, prompts)
                .await
                .map_err(|error| match error {
                    PipelineError::Denied(denied) => OverwriteRefusal::Denied(denied),
                    PipelineError::NotFound => OverwriteRefusal::NotFound,
                    PipelineError::Invalid(e) => {
                        OverwriteRefusal::Failed(format!("invalid run pipeline: {e}"))
                    }
                    PipelineError::Storage(e) => OverwriteRefusal::Failed(e),
                    other => OverwriteRefusal::Failed(format!("{other:?}")),
                })
        })
    }

    fn last_version<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Option<PipelineVersionRef>> {
        Box::pin(async move { self.0.get().ok()?.last_version(id).await })
    }

    fn import<'a>(
        &'a self,
        actor: &'a Actor,
        document: &'a str,
        projects: &'a [String],
    ) -> BoxFuture<'a, Result<String, ImportRefusal>> {
        Box::pin(async move {
            let pipelines = self.0.get().map_err(ImportRefusal::Failed)?;
            let imported = pipelines
                .import_document_in(actor, document, &[], projects)
                .await
                .map_err(|error| match error {
                    PipelineError::Denied(denied) => ImportRefusal::Denied(denied),
                    PipelineError::Storage(e) | PipelineError::BadRequest(e) => {
                        ImportRefusal::Failed(e)
                    }
                    other => ImportRefusal::Failed(format!("{other:?}")),
                })?;
            // Born a test pipeline, stamped by the extensions, as `POST
            // /pipelines/import` settles it.
            pipelines.settle_created(actor, &imported.id).await;
            Ok(imported.id)
        })
    }
}
