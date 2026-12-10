//! The setup of the starter pipelines (CORE-521, CONTEXT.md « Run
//! d'initialisation »): `POST /starter-pipelines/setup`, `pdo
//! starter-pipelines setup`. Given a Projet and an optional source branch,
//! it ensures the setup pipeline and creates its Run there.
//!
//! The setup pipeline is embedded in the binary
//! ([`pdo_skill::domain::seed::STARTER_SETUP_PIPELINE`]) and imported only
//! when the registry holds no pipeline with its id: one the team edited is
//! used as it is. Imported, it is a test pipeline, as every import; the route
//! never validates it.
//!
//! A pipeline named as the setup pipeline, under another id, is used as well:
//! the import would not reuse its name, and would import a copy on every
//! setup. Two setups at once import it once.
//!
//! Before anything exists, the route asks `run` × `create` in the Projet,
//! checks the Projet can launch a Run (it exists, it has a repository), then
//! asks `pipeline` × `create` in it when it imports: a refusal creates
//! nothing.

use std::sync::Arc;

use axum::extract::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use pdo_skill::domain::seed::{STARTER_SETUP_PIPELINE, STARTER_SETUP_PIPELINE_ID};
use serde::Deserialize;
use tracing::error;
use ts_rs::TS;

use crate::application::create_run::CreateRunRequest;
use crate::application::ports::ImportRefusal;
use crate::Runs;

/// Held while a setup looks for the setup pipeline and imports it.
static SETUP_IMPORT: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The name of the Run d'initialisation.
pub const STARTER_SETUP_RUN_NAME: &str = "Set up starter pipelines";

/// What `POST /starter-pipelines/setup` asks for.
#[derive(Deserialize, Debug, TS)]
#[serde(deny_unknown_fields)]
#[ts(export, optional_fields = nullable)]
pub struct StarterSetupRequest {
    /// The Projet the Run d'initialisation is launched in: its primary
    /// repository is the one the agent reads.
    pub project_id: String,
    /// The branch the Run starts from; omitted or blank, the Projet's
    /// default, as New Run.
    #[serde(default)]
    pub source_branch: Option<String>,
}

fn refused(status: StatusCode, error: impl Into<String>) -> Response {
    (status, Json(serde_json::json!({ "error": error.into() }))).into_response()
}

impl Runs {
    /// `POST /starter-pipelines/setup`: the Run d'initialisation of `asked`'s
    /// Projet, created as `actor`, answered as `POST /runs` answers (`201`
    /// and its `run_id`).
    pub async fn set_up_starter_pipelines(
        self: &Arc<Self>,
        actor: &Actor,
        asked: StarterSetupRequest,
    ) -> Response {
        let project = asked.project_id.trim().to_string();
        if project.is_empty() {
            return refused(StatusCode::BAD_REQUEST, "project_id is required");
        }
        let projects = vec![project.clone()];
        // Asked here, before the import, so that a refusal imports nothing;
        // `create_run` asks it again, as every creation does.
        let create = Operation::new(ResourceKind::Run, Verb::Create).in_projects(projects.clone());
        if let Err(denied) = self.authorize(actor, &create).await {
            return denied.into_response();
        }
        let source_branch = asked
            .source_branch
            .map(|branch| branch.trim().to_string())
            .filter(|branch| !branch.is_empty());
        let mut run: CreateRunRequest = match serde_json::from_value(serde_json::json!({
            "pipeline": STARTER_SETUP_PIPELINE_ID,
            "pipeline_id": STARTER_SETUP_PIPELINE_ID,
            "input": "",
            "project_id": project,
            "source_branch": source_branch,
            "name": STARTER_SETUP_RUN_NAME,
            "auto_name": false,
        })) {
            Ok(run) => run,
            Err(e) => return refused(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        };
        // The Projet's repositories, before the import: an unknown Projet or
        // one without a repository imports nothing.
        if let Err((status, body)) = self.apply_launch_defaults(&mut run, false).await {
            return (status, Json(body)).into_response();
        }
        // One setup at a time looks for the setup pipeline and imports it:
        // two at once would import it twice.
        let ensured = {
            let _one_at_a_time = SETUP_IMPORT.lock().await;
            self.ensure_setup_pipeline(actor, &projects).await
        };
        match ensured {
            Ok(id) => {
                run.pipeline = id.clone();
                run.pipeline_id = Some(id);
            }
            Err(ImportRefusal::Denied(denied)) => return denied.into_response(),
            Err(ImportRefusal::Failed(why)) => {
                error!("the setup pipeline did not import: {why}");
                return refused(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("the setup pipeline did not import: {why}"),
                );
            }
        }
        self.create_run(actor, run, Vec::new(), None).await
    }

    /// The id of the setup pipeline: the one with its id, else the one with
    /// its name (the import would not take a name already used, and would
    /// import a copy on every setup), else the one imported now, asking
    /// `pipeline` × `create` in `projects`.
    async fn ensure_setup_pipeline(
        &self,
        actor: &Actor,
        projects: &[String],
    ) -> Result<String, ImportRefusal> {
        if self.source_pipelines.exists(STARTER_SETUP_PIPELINE_ID) {
            return Ok(STARTER_SETUP_PIPELINE_ID.to_string());
        }
        if let Some(id) = self.source_pipelines.named(STARTER_SETUP_PIPELINE_ID) {
            return Ok(id);
        }
        self.source_pipelines
            .import(actor, STARTER_SETUP_PIPELINE, projects)
            .await
    }
}
