//! The harnesses a pipeline would launch, read before its Run exists (API
//! 0.48, `Host::pipeline_harnesses`): the pipeline of the library, the
//! Projet and the Agent a creation would name, resolved for the Actor who
//! asks as [`run_harnesses`] resolves the Run that Actor creates. What the
//! Affectation of that Run would carry, without creating anything.

use std::path::{Component, Path};

use pdo_extension_api::{HarnessesQuery, HarnessesUnread, PipelineHarnesses, RunAgentChoice};
use pdo_harness::agent_choice::AgentChoice;
use pdo_kernel::authorization::{authorize_read, Denied};
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use pdo_pipeline::domain::pipeline::parse_pipeline;
use pdo_workspace::application::read_access::read_project;
use tracing::error;

use crate::application::agent_chain::run_harnesses;
use crate::application::paths::resolve_pipeline_path;
use crate::Runs;

/// The Agent a creation names, as the resolver reads it; a choice this
/// daemon does not know inherits.
fn agent_choice_of(choice: RunAgentChoice) -> AgentChoice {
    match choice {
        RunAgentChoice::Profile { profile_id } => AgentChoice::Profile { profile_id },
        RunAgentChoice::Custom {
            harness,
            model,
            effort,
        } => AgentChoice::Custom {
            harness,
            model,
            effort,
        },
        _ => AgentChoice::Inherit,
    }
}

/// Whether `id` names a pipeline of the library: one plain file name, never
/// a path out of it.
fn is_library_id(id: &str) -> bool {
    let mut components = Path::new(id).components();
    matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none()
}

fn pipeline_not_found(id: &str) -> HarnessesUnread {
    HarnessesUnread::new(404, format!("pipeline not found: {id}"))
}

fn project_not_found(id: &str) -> HarnessesUnread {
    HarnessesUnread::new(404, format!("project not found: {id}"))
}

/// A refused read: as unknown when it conceals, else `403` and its sentence.
fn refused(denied: Denied, unknown: HarnessesUnread) -> HarnessesUnread {
    if denied.is_concealed() {
        unknown
    } else {
        HarnessesUnread::new(403, denied.sentence())
    }
}

impl Runs {
    /// The harnesses the Run `query` describes would launch, for `actor`:
    /// `pipeline` × `read` on the pipeline, and `project` × `read` on the
    /// Projet it names, asked first.
    pub async fn pipeline_harnesses(
        &self,
        actor: &Actor,
        query: HarnessesQuery,
    ) -> Result<PipelineHarnesses, HarnessesUnread> {
        let id = query.pipeline_id.trim();
        if id.is_empty() {
            return Err(HarnessesUnread::new(400, "name a pipeline (pipeline_id)"));
        }
        if !is_library_id(id) {
            return Err(pipeline_not_found(id));
        }
        // As `GET /pipelines/{id}` asks it: a read of the shared
        // configuration, in no Projet and without target.
        let read = Operation::new(ResourceKind::Pipeline, Verb::Read);
        authorize_read(self.extensions(), actor, &read)
            .map_err(|denied| refused(denied, pipeline_not_found(id)))?;
        let project = query
            .project_id
            .as_deref()
            .map(str::trim)
            .filter(|project| !project.is_empty());
        if let Some(project) = project {
            authorize_read(self.extensions(), actor, &read_project(project))
                .map_err(|denied| refused(denied, project_not_found(project)))?;
            match self.projects.project(project).await {
                Ok(Some(_)) => {}
                Ok(None) => return Err(project_not_found(project)),
                Err(e) => {
                    error!("the Projets cannot be read: {e}");
                    return Err(HarnessesUnread::new(500, "project store unavailable"));
                }
            }
        }
        let path = resolve_pipeline_path(&self.repo_root, id);
        let yaml = std::fs::read_to_string(&path).map_err(|_| pipeline_not_found(id))?;
        let pipeline = parse_pipeline(&yaml)
            .map_err(|e| HarnessesUnread::new(500, format!("pipeline parse error: {e}")))?
            .pipeline;
        let choice = query.agent_choice.map(agent_choice_of);
        let harnesses = run_harnesses(
            self,
            project,
            Some(actor),
            choice.as_ref(),
            query.harness.as_deref(),
            Some(&pipeline),
        )
        .await;
        Ok(harnesses.previewed())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_id_is_one_plain_file_name() {
        assert!(is_library_id("review-loop"));
        for outside in ["../secret", "a/b", "/etc/passwd", ".", ".."] {
            assert!(!is_library_id(outside), "{outside}");
        }
    }

    #[test]
    fn a_creation_s_agent_reads_as_the_resolver_s() {
        assert_eq!(
            agent_choice_of(RunAgentChoice::profile("fast")),
            AgentChoice::Profile {
                profile_id: "fast".into()
            }
        );
        assert_eq!(
            agent_choice_of(RunAgentChoice::custom("pi")),
            AgentChoice::Custom {
                harness: "pi".into(),
                model: None,
                effort: None
            }
        );
    }

    #[test]
    fn a_concealed_refusal_reads_as_unknown() {
        let unknown = pipeline_not_found("p");
        let concealed = refused(Denied::new("no").concealed(), unknown.clone());
        assert_eq!(concealed, unknown);
        let open = refused(Denied::new("no"), unknown);
        assert_eq!(open.status, 403);
    }
}
