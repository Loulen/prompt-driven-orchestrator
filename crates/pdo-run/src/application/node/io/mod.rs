//! A node's inputs and outputs as the node panel reads them.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use serde::Serialize;
use ts_rs::TS;

use crate::application::node::outputs::output_missing;
use crate::application::scheduler::frontmatter::incoming_frontmatter;
use crate::domain::input_resolution::{absent_sources, Absence, Routing};
use crate::domain::state::RunState;
use pdo_pipeline::domain::pipeline::{PipelineDef, PortType};

mod files;
mod live;

pub use files::*;
pub use live::*;

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct FileInfo {
    pub path: String,
    pub exists: bool,
    pub size: Option<u64>,
    /// Sorted by field, so the panel's labels keep their place across reads.
    #[ts(type = "Record<string, unknown> | null")]
    pub frontmatter: Option<BTreeMap<String, serde_json::Value>>,
    /// #796: the file predates the execution whose output it is displayed as.
    /// An output file that was on disk BEFORE this node's iteration started
    /// (`IterationInfo::started_at`) was not written by the session shown as
    /// running: it survived a same-iter re-spawn (ADR-0049) or travelled in
    /// through git from a previous run of the same pipeline (a child run created
    /// from a branch that carries `.pdo/artifacts/`). Such a file must never be
    /// read as the current verdict. Absent from the wire when `false`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inherited: bool,
    /// When the file was written: its mtime as RFC 3339 (UTC, milliseconds),
    /// never later than its iteration's completion for an output. Absent when
    /// the file does not exist or its mtime cannot be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub modified_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct PortIO {
    pub port: String,
    /// An input that pools several files: fed by a `repeated` edge, or by two
    /// edges of the same name. Always `false` on an output.
    pub repeated: bool,
    pub port_type: PortType,
    pub files: Vec<FileInfo>,
    /// An output with nothing on the blackboard yet, by the completion guard's
    /// own rule (`outputs::output_missing`): an
    /// inherited file counts as present. Always `false` on an input.
    pub missing: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct NodeIO {
    pub inputs: Vec<PortIO>,
    pub outputs: Vec<PortIO>,
    /// The live artifacts of the iteration (ADR-0089): the declared ones, then
    /// the ones the node published freely.
    pub live: Vec<LiveArtifactIO>,
}

/// Resolve the input/output file view of `node_id` at `iter` for the inspector
/// `/io` endpoint.
///
/// `run_state` is the run's projection (#353): `repeated`/pooled inputs enumerate
/// one file per COMPLETED source iteration via [`RunState::completed_iters`], so
/// the inspector shows the *resolvable* set — not "everything on disk", which
/// would surface artifacts of failed iterations. Works identically for live and
/// archived runs (#315): the projection comes from the durable event log, never
/// purged by archival; only *where files are read* differs.
///
/// `vars` are the Run's resolved variables: with them, a source whose edge into
/// `node_id` did not fire at the iteration read is no input, as at spawn
/// (ADR-0082, CORE-651).
pub fn resolve(
    reads: &dyn pdo_runner::application::reads::Reads,
    pipeline: &PipelineDef,
    artifacts_dir: &Path,
    node_id: &str,
    iter: i64,
    run_state: &RunState,
    vars: &HashMap<String, serde_yaml::Value>,
) -> NodeIO {
    let node = pipeline.nodes.iter().find(|n| n.id == node_id);
    let node = match node {
        Some(n) => n,
        None => {
            return NodeIO {
                inputs: vec![],
                outputs: vec![],
                live: vec![],
            }
        }
    };

    // Inputs are EMERGENT (#149): derived from incoming edges, not declared on
    // the node. The edge-walk + iteration decision (source's latest-COMPLETED
    // iter for a single wire, COMPLETED iters for a `repeated` pool) lives in
    // ONE place — `input_resolution::resolve_consumer_inputs` (#370) — never
    // re-derived here. This resolver's own job is the projection: add a disk
    // stat (`FileInfo`) per resolved path, and POOL same-named edges into one
    // logical list input.
    // An iteration that already ended shows what it read: the laps completed by its end (CORE-489).
    let (source_iters, repeated_iters) =
        crate::domain::input_resolution::resolved_iters_as_of(pipeline, run_state, node_id, iter);
    let resolved = crate::domain::input_resolution::resolve_consumer_inputs(
        pipeline,
        artifacts_dir,
        node_id,
        iter,
        &source_iters,
        &repeated_iters,
    );
    // ADR-0082: a convergence consumes only the branches that fired. A source
    // pruned, or whose edge into this node did not fire at the iteration read,
    // is no input of this node: the same rule the spawn applies.
    let absent = absent_sources(
        pipeline,
        run_state,
        node_id,
        iter,
        &Routing {
            source_iters: &source_iters,
            frontmatter_by_node: &incoming_frontmatter(pipeline, &source_iters, artifacts_dir),
            vars,
        },
    );

    let mut inputs: Vec<PortIO> = Vec::new();
    let mut input_index: HashMap<String, usize> = HashMap::new();

    for input in resolved {
        if absent.get(&input.source_node) == Some(&Absence::NotTaken) {
            continue;
        }
        // A `files` source hands over its folder: list the files in it.
        let mut files: Vec<FileInfo> = input
            .paths
            .iter()
            .flat_map(|p| {
                if input.folder {
                    list_port_files(artifacts_dir, p, |_| true)
                } else {
                    vec![file_info_with_frontmatter(artifacts_dir, p)]
                }
            })
            .collect();
        // #779: a Start-sourced input also exposes the run's non-image
        // attachments (`_input/<file>`), so the panel shows they arrived. Images
        // stay on the Start inspector's thumbnails (`input_images`).
        if input.from_start {
            files.extend(input_attachment_files(artifacts_dir));
        }

        match input_index.get(&input.port) {
            // Two edges sharing a target name make the input a list, whatever
            // each edge's own `repeated` flag says.
            Some(&idx) => {
                let pooled: &mut PortIO = &mut inputs[idx];
                pooled.repeated = true;
                pooled.files.extend(files);
            }
            None => {
                input_index.insert(input.port.clone(), inputs.len());
                inputs.push(PortIO {
                    port: input.port,
                    repeated: input.repeated,
                    port_type: if input.folder {
                        PortType::Files
                    } else {
                        PortType::Markdown
                    },
                    files,
                    missing: false,
                });
            }
        }
    }

    // Entry-node fallback: a node with no incoming edges that still expects a
    // `task` reads the run's `_input` (preserves existing single-entry pipelines).
    if inputs.is_empty() && node.inputs.iter().any(|p| p.name == "task") {
        let path = crate::domain::blackboard::input_path(artifacts_dir);
        let mut files = vec![file_info_with_frontmatter(artifacts_dir, &path)];
        files.extend(input_attachment_files(artifacts_dir));
        inputs.push(PortIO {
            port: "task".into(),
            repeated: false,
            port_type: PortType::Markdown,
            files,
            missing: false,
        });
    }

    // #796: the instant this execution started. Anything on disk older than it
    // is inherited, not produced — flagged, never hidden (ADR-0049 wants the
    // human to see the partial output a fresh agent builds on).
    let not_before = execution_started_at(run_state, node_id, iter);
    // #796: an artifact git can name was checked out with the worktree, not
    // written by any session of this run (the completion commit never stages
    // `.pdo/artifacts/`). Inherited regardless of its mtime.
    let tracked = git_tracked_paths(reads, artifacts_dir, node_id, iter);
    let completed_at = iteration_completed_at(run_state, node_id, iter);

    let mut outputs: Vec<PortIO> = Vec::new();
    for output_port in &node.outputs {
        let missing = output_missing(output_port, node_id, iter, artifacts_dir);
        match output_port.port_type {
            PortType::Image | PortType::ImageList | PortType::Files => {
                let port_dir = crate::domain::blackboard::port_dir(
                    artifacts_dir,
                    node_id,
                    iter,
                    &output_port.name,
                );
                let mut files = if output_port.port_type == PortType::Files {
                    list_port_files(artifacts_dir, &port_dir, |_| true)
                } else {
                    list_image_files(artifacts_dir, &port_dir)
                };
                mark_inherited(artifacts_dir, &mut files, not_before, &tracked);
                clamp_to_completion(&mut files, completed_at);
                outputs.push(PortIO {
                    port: output_port.name.clone(),
                    // An output never accumulates: that belongs to the edge.
                    repeated: false,
                    port_type: output_port.port_type,
                    files,
                    missing,
                });
            }
            PortType::Markdown => {
                let path = crate::domain::blackboard::artifact_path(
                    artifacts_dir,
                    node_id,
                    iter,
                    &output_port.name,
                );
                let mut files =
                    output_file_and_notes(artifacts_dir, &path, file_info_with_frontmatter);
                mark_inherited(artifacts_dir, &mut files, not_before, &tracked);
                clamp_to_completion(&mut files, completed_at);
                outputs.push(PortIO {
                    port: output_port.name.clone(),
                    // An output never accumulates: that belongs to the edge.
                    repeated: false,
                    port_type: output_port.port_type,
                    files,
                    missing,
                });
            }
            // Plain `file_info`: html has no frontmatter to parse.
            PortType::Html => {
                let path = crate::domain::blackboard::artifact_path_html(
                    artifacts_dir,
                    node_id,
                    iter,
                    &output_port.name,
                );
                let mut files = output_file_and_notes(artifacts_dir, &path, file_info);
                mark_inherited(artifacts_dir, &mut files, not_before, &tracked);
                clamp_to_completion(&mut files, completed_at);
                outputs.push(PortIO {
                    port: output_port.name.clone(),
                    // An output never accumulates: that belongs to the edge.
                    repeated: false,
                    port_type: output_port.port_type,
                    files,
                    missing,
                });
            }
        }
    }

    let live = resolve_live(node, artifacts_dir, iter, not_before, &tracked);

    NodeIO {
        inputs,
        outputs,
        live,
    }
}

/// When the execution of `node_id` at `iter` started (#796): the iteration's
/// `started_at` — re-posed by every same-iter re-spawn, so it always names the
/// LATEST session. A node that never started falls back to the run's own start:
/// a file older than the run itself cannot be this run's work. `None` when
/// neither is known (no flag is then raised — the wire stays as before).
pub fn execution_started_at(
    run_state: &RunState,
    node_id: &str,
    iter: i64,
) -> Option<chrono::DateTime<chrono::Utc>> {
    let iteration_start = run_state
        .nodes
        .get(node_id)
        .and_then(|n| n.iterations.iter().find(|i| i.iter == iter))
        .and_then(|i| i.started_at.as_deref());
    let ts = iteration_start.or(run_state.started_at.as_deref())?;
    chrono::DateTime::parse_from_rfc3339(ts)
        .ok()
        .map(|dt| dt.with_timezone(&chrono::Utc))
}

/// When the iteration `iter` of `node_id` completed, if it did.
fn iteration_completed_at<'a>(
    run_state: &'a RunState,
    node_id: &str,
    iter: i64,
) -> Option<&'a str> {
    run_state
        .nodes
        .get(node_id)
        .and_then(|n| n.iterations.iter().find(|i| i.iter == iter))
        .and_then(|i| i.completed_at.as_deref())
}

/// Does `path` predate `not_before`? A missing file or an unreadable mtime is
/// never inherited — the ordinary "not written yet" state.
pub fn predates(path: &Path, not_before: chrono::DateTime<chrono::Utc>) -> bool {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .map(chrono::DateTime::<chrono::Utc>::from)
        .is_some_and(|mtime| mtime < not_before)
}

#[cfg(test)]
mod tests;
