//! The Modèle d'interface of a node: kept beside the pipeline's prompts,
//! named by its content (`domain::pipeline::interface_template`). Uploading
//! one keeps the file and answers the field the node then carries; the editor
//! (or `pdo pipeline template set`) writes that field into the pipeline.

use std::collections::BTreeMap;

use pdo_kernel::{Actor, Operation, ResourceKind, Verb};

use super::error::PipelineError;
use super::pipelines::Pipelines;
use crate::domain::pipeline::{
    accept_template, is_template_sha256, referenced_templates, InterfaceTemplate, PipelineDef,
};

impl Pipelines {
    /// Keep the template `bytes`, uploaded as `file`, for the pipeline `id`:
    /// the field a node carries to name it (without Consigne du modèle). A
    /// file that is not HTML or weighs more than 1 MiB is refused with its
    /// reason, and nothing is written.
    pub fn put_interface_template(
        &self,
        actor: &Actor,
        id: &str,
        file: &str,
        bytes: &[u8],
    ) -> Result<InterfaceTemplate, PipelineError> {
        self.authorize(
            actor,
            Operation::new(ResourceKind::Pipeline, Verb::Update).on(id),
        )?;
        if !self.registry.exists(id) {
            return Err(PipelineError::NotFound);
        }
        let accepted = accept_template(file, bytes).map_err(PipelineError::Template)?;
        self.registry
            .put_template(id, &accepted.sha256, &accepted.html)
            .map_err(PipelineError::Storage)?;
        Ok(accepted.named(None))
    }

    /// The template `sha256` of the pipeline `id`, as it was uploaded.
    pub fn interface_template(
        &self,
        actor: &Actor,
        id: &str,
        sha256: &str,
    ) -> Result<String, PipelineError> {
        self.authorize(
            actor,
            Operation::new(ResourceKind::Pipeline, Verb::Read).on(id),
        )?;
        if !self.registry.exists(id) {
            return Err(PipelineError::NotFound);
        }
        if !is_template_sha256(sha256) {
            return Err(PipelineError::BadRequest(
                "a template is named by its SHA-256, 64 lowercase hex digits".into(),
            ));
        }
        self.registry
            .template(id, sha256)
            .ok_or(PipelineError::TemplateNotFound)
    }

    /// The templates of the pipeline `id` that `pipeline` names, by SHA-256:
    /// what a copy of it (duplicate, kept version, export) carries along.
    pub(crate) fn templates_named(
        &self,
        id: &str,
        pipeline: &PipelineDef,
    ) -> BTreeMap<String, String> {
        referenced_templates(pipeline)
            .into_iter()
            .filter_map(|sha256| {
                let html = self.registry.template(id, &sha256)?;
                Some((sha256, html))
            })
            .collect()
    }
}
