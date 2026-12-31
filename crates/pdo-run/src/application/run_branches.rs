//! `GET /runs/{run_id}/branches`: the branches a Run took, lap by lap
//! ([`crate::domain::branches`]). Apart from the Run's detail, which every event
//! reads again and must not pay for the laps.

use std::collections::HashMap;
use std::path::PathBuf;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

use crate::application::events::load_projected;
use crate::application::paths::{archived_or_live_artifacts_dir, archived_or_live_pipeline_yaml};
use crate::application::scheduler::frontmatter::{
    completed_frontmatter_read_by, resolve_run_variables, resolve_source_frontmatter,
};
use crate::domain::blackboard::artifact_path;
use crate::domain::branches::{Fields, LastEdit, Outputs, Reader};
use crate::domain::state::RunState;
use crate::Runs;
use pdo_pipeline::domain::pipeline::{parse_pipeline, PipelineDef, PortType};

pub async fn run_branches(runs: &Runs, run_id: &str) -> Response {
    let (events, run_state) = match load_projected(runs, run_id).await {
        Ok(loaded) => loaded,
        Err(resp) => return *resp,
    };
    let yaml_path = archived_or_live_pipeline_yaml(runs, &run_state, run_id);
    let artifacts_dir = archived_or_live_artifacts_dir(runs, &run_state, run_id);
    // One file per node and per lap: not on the thread that serves the others.
    let read = tokio::task::spawn_blocking(move || {
        let yaml = std::fs::read_to_string(&yaml_path).ok()?;
        let pipeline = parse_pipeline(&yaml).ok()?.pipeline;
        let vars = resolve_run_variables(&pipeline, &events);
        let file = std::fs::metadata(&yaml_path).and_then(|file| file.modified());
        let edit = LastEdit::of(&pipeline, &events, &run_state, file.ok());
        let mut outputs = Artifacts {
            pipeline: &pipeline,
            dir: artifacts_dir,
            read: HashMap::new(),
        };
        let reader = Reader {
            pipeline: &pipeline,
            events: &events,
            run_state: &run_state,
            vars: &vars,
            edit,
            outputs: &mut outputs,
        };
        Some(reader.read())
    });
    match read.await.ok().flatten() {
        Some(branches) => Json(branches).into_response(),
        None => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": "could not load run pipeline" })),
        )
            .into_response(),
    }
}

/// The artifacts of a Run, each file read once.
struct Artifacts<'a> {
    pipeline: &'a PipelineDef,
    dir: PathBuf,
    read: HashMap<(String, i64), Fields>,
}

impl Outputs for Artifacts<'_> {
    fn completed(&mut self, run_state: &RunState) -> HashMap<String, Fields> {
        let Self {
            pipeline,
            dir,
            read,
        } = self;
        completed_frontmatter_read_by(pipeline, run_state, |node_id, lap| {
            read.entry((node_id.to_string(), lap))
                .or_insert_with(|| resolve_source_frontmatter(pipeline, node_id, lap, dir))
                .clone()
        })
    }

    fn missing(&mut self, node_id: &str, lap: i64) -> Vec<String> {
        let node = self.pipeline.nodes.iter().find(|n| n.id == node_id);
        let ports = node.into_iter().flat_map(|n| &n.outputs);
        ports
            .filter(|port| port.port_type == PortType::Markdown)
            .filter(|port| !artifact_path(&self.dir, node_id, lap, &port.name).exists())
            .map(|port| port.name.clone())
            .collect()
    }
}
