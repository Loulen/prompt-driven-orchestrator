//! A node iteration's **Transcript** (CONTEXT.md): which file holds it, then a
//! page of its normalized entries or one tool call's detail, read through the
//! harness context's reader (`pdo_harness::adapters::transcript_reader`).
//!
//! The file is the one the iteration's **frozen** launch names (ADR-0046): its
//! harness, its pinned session id, where it worked (its frozen isolation), and
//! the store root of that harness for this Run (the staged home while a
//! sandboxed Run lives, the host store otherwise) — the same resolution the
//! liveness sweep and the cost fold read.

use std::path::{Path, PathBuf};

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use pdo_harness::adapters::background_work_reader::BackgroundWorkReader;
use pdo_harness::adapters::transcript_reader::TranscriptReader;
use pdo_harness::transcript::{LastQuestion, TranscriptPage};
use pdo_runner::application::sandboxes::TranscriptLocations;

use crate::application::events::load_projected;
use crate::application::node::launch::{
    find_launch_claude_root, find_launch_harness, find_launch_node_started_payload,
    find_launch_session_id, find_node_type, node_run_isolation,
};
use crate::application::paths::run_dir;
use crate::domain::{attempt, event, state};
use crate::Runs;

/// The largest page a caller may ask for.
pub const MAX_PAGE: usize = 200;

/// Where a node iteration's transcript is, as far as PDO can tell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TranscriptSource {
    /// PDO reads no transcript here: a node that runs no agent, or a harness
    /// with no reader. `harness` names it when known.
    Unavailable { harness: Option<String> },
    /// A readable harness whose file is not there (yet).
    NotWritten { harness: Option<String> },
    /// The file to read, with the harness that wrote it.
    File { harness: String, path: PathBuf },
}

/// What the transcript of a node iteration is looked up by: its frozen
/// launch's harness, where its session worked (a path of the daemon), the
/// `projects/` root its launch named and its pinned conversation id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranscriptLookup {
    pub harness: String,
    pub working_dir: PathBuf,
    /// The launch's `CLAUDE_CONFIG_DIR`'s `projects/`, `None` for the
    /// store's own.
    pub claude_root: Option<PathBuf>,
    pub session_id: Option<String>,
}

/// What to look the transcript of `(node_id, iter)` up by, or, when there is
/// nothing to look up (no agent, no launch, no reader), what PDO can tell.
pub fn lookup(
    events: &[event::Event],
    run_state: &state::RunState,
    run_dir: &Path,
    node_id: &str,
    iter: i64,
) -> Result<TranscriptLookup, TranscriptSource> {
    if matches!(find_node_type(run_state, node_id), Some(kind) if kind != "agent") {
        return Err(TranscriptSource::Unavailable { harness: None });
    }
    if find_launch_node_started_payload(events, node_id, iter).is_none() {
        let harness = run_state
            .nodes
            .get(node_id)
            .and_then(|node| node.harness.clone());
        return Err(match harness {
            Some(h) if !pdo_harness::probes::can_read_transcript(&h) => {
                TranscriptSource::Unavailable { harness: Some(h) }
            }
            harness => TranscriptSource::NotWritten { harness },
        });
    }
    // The floor of a launch that named no harness (ADR-0046).
    let harness = find_launch_harness(events, node_id, iter)
        .unwrap_or_else(|| pdo_harness::registry::CLAUDE.to_string());
    if !pdo_harness::probes::can_read_transcript(&harness) {
        return Err(TranscriptSource::Unavailable {
            harness: Some(harness),
        });
    }
    let working_dir = match run_state.session_folder() {
        Some(folder) => folder.to_path_buf(),
        None => pdo_workspace::domain::worktree_layout::node_tree_in(
            run_dir,
            run_state.place.no_repo,
            node_run_isolation(events, run_state, node_id, iter),
            node_id,
            iter,
        ),
    };
    Ok(TranscriptLookup {
        harness,
        working_dir,
        claude_root: find_launch_claude_root(events, node_id, iter),
        session_id: find_launch_session_id(events, node_id, iter),
    })
}

/// Resolve the transcript of `(node_id, iter)` from the Run's events.
pub fn locate(
    events: &[event::Event],
    run_state: &state::RunState,
    run_dir: &Path,
    node_id: &str,
    iter: i64,
    roots: &TranscriptLocations,
) -> TranscriptSource {
    let wanted = match lookup(events, run_state, run_dir, node_id, iter) {
        Ok(wanted) => wanted,
        Err(source) => return source,
    };
    // A copy (mirror, Transcript gardé) holds every conversation under its
    // own root, the one a `CLAUDE_CONFIG_DIR` launch wrote included.
    let claude_root = wanted
        .claude_root
        .filter(|_| !roots.ignores_config_dirs)
        .unwrap_or_else(|| roots.projects_root.clone());
    match pdo_harness::adapters::transcripts::resolve_transcript(
        &wanted.harness,
        roots.stores.root_for(&wanted.harness, &claude_root),
        &wanted.working_dir,
        wanted.session_id.as_deref(),
    ) {
        Some(path) => TranscriptSource::File {
            harness: wanted.harness,
            path,
        },
        None => TranscriptSource::NotWritten {
            harness: Some(wanted.harness),
        },
    }
}

/// `GET /runs/{run_id}/nodes/{node_id}/transcript`: a page of the iteration's
/// transcript, from entry `after`, at most `limit` entries.
pub async fn page(
    state: &Runs,
    run_id: &str,
    node_id: &str,
    iter: i64,
    after: usize,
    limit: usize,
) -> Response {
    let source = match source(state, run_id, node_id, iter).await {
        Ok(source) => source,
        Err(response) => return *response,
    };
    let limit = limit.clamp(1, MAX_PAGE);
    let page = match source {
        TranscriptSource::Unavailable { harness } => TranscriptPage::unavailable(harness),
        TranscriptSource::NotWritten { harness } => TranscriptPage::empty(harness),
        TranscriptSource::File { harness, path } => {
            let read = tokio::task::spawn_blocking(move || {
                TranscriptReader::shared()
                    .page(&harness, &path, after, limit)
                    .or_else(|e| {
                        if e.kind() == std::io::ErrorKind::NotFound {
                            Ok(TranscriptPage::empty(Some(harness)))
                        } else {
                            Err(e)
                        }
                    })
            })
            .await;
            match read {
                Ok(Ok(page)) => page,
                Ok(Err(e)) => return internal(format!("cannot read the transcript: {e}")),
                Err(e) => return internal(format!("transcript read panicked: {e}")),
            }
        }
    };
    Json(page).into_response()
}

/// `GET /runs/{run_id}/nodes/{node_id}/transcript/tools/{index}`: the input
/// and the output of the tool call at `index`, read on demand.
pub async fn tool_detail(
    state: &Runs,
    run_id: &str,
    node_id: &str,
    iter: i64,
    index: usize,
) -> Response {
    let (harness, path) = match source(state, run_id, node_id, iter).await {
        Ok(TranscriptSource::File { harness, path }) => (harness, path),
        Ok(_) => return not_found("no transcript for this node iteration"),
        Err(response) => return *response,
    };
    let read = tokio::task::spawn_blocking(move || {
        TranscriptReader::shared().tool_detail(&harness, &path, index)
    })
    .await;
    match read {
        Ok(Ok(Some(detail))) => Json(detail).into_response(),
        Ok(Ok(None)) => not_found("no tool call at this index"),
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => {
            not_found("no transcript for this node iteration")
        }
        Ok(Err(e)) => internal(format!("cannot read the transcript: {e}")),
        Err(e) => internal(format!("transcript read panicked: {e}")),
    }
}

/// The latest native question of `(node_id, iter)`'s transcript, with the
/// harness that wrote it (CORE-366): `None` when PDO reads no transcript for
/// it; `(harness, None)` when no question was asked (or nothing is written
/// yet).
pub async fn last_question(
    state: &Runs,
    run_id: &str,
    node_id: &str,
    iter: i64,
) -> Result<Option<(String, Option<LastQuestion>)>, String> {
    let run = RunTranscripts::load(state, run_id)
        .await
        .map_err(|_| format!("run {run_id} could not be read"))?;
    let (harness, path) = match run.locate(node_id, iter) {
        TranscriptSource::Unavailable { .. } => return Ok(None),
        TranscriptSource::NotWritten { harness } => {
            return Ok(harness.map(|harness| (harness, None)))
        }
        TranscriptSource::File { harness, path } => (harness, path),
    };
    let named = harness.clone();
    let read = tokio::task::spawn_blocking(move || {
        TranscriptReader::shared()
            .with_index(&harness, &path, |index| index.last_question())
            .map(|last| (harness, last))
    })
    .await
    .map_err(|e| format!("transcript read panicked: {e}"))?;
    match read {
        Ok(found) => Ok(Some(found)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Some((named, None))),
        Err(e) => Err(format!("cannot read the transcript: {e}")),
    }
}

/// Whether the agent of `(node_id, iter)` has **background work** still open,
/// by its whole transcript read with its harness's own capability (CORE-496,
/// CORE-740, ADR-0113): a turn end then neither declares the wait nor
/// auto-completes the node. `false` when PDO reads no transcript for it, or the
/// file is not there: nothing seen open.
pub async fn background_work_open(state: &Runs, run_id: &str, node_id: &str, iter: i64) -> bool {
    let Ok(run) = RunTranscripts::load(state, run_id).await else {
        return false;
    };
    let (node_id, iter) = (node_id.to_string(), iter);
    tokio::task::spawn_blocking(move || run.background_work_open(&node_id, iter))
        .await
        .unwrap_or(false)
}

async fn source(
    state: &Runs,
    run_id: &str,
    node_id: &str,
    iter: i64,
) -> Result<TranscriptSource, Box<Response>> {
    let run = RunTranscripts::load(state, run_id).await?;
    if !run.run_state.nodes.contains_key(node_id)
        && !run.run_state.node_defs.iter().any(|nd| nd.id == node_id)
    {
        return Err(Box::new(not_found("node not found in run")));
    }
    Ok(run.locate(node_id, iter))
}

/// What locating the transcripts of a Run's node iterations reads, loaded once:
/// its events, its state, where it works and its store roots.
pub struct RunTranscripts {
    pub events: Vec<event::Event>,
    pub run_state: state::RunState,
    run_dir: PathBuf,
    roots: TranscriptLocations,
}

impl RunTranscripts {
    /// Load the Run `run_id`; the error is the response to answer.
    pub async fn load(state: &Runs, run_id: &str) -> Result<Self, Box<Response>> {
        let (events, run_state) = load_projected(state, run_id).await?;
        Self::of(state, events, run_state).map_err(|e| Box::new(internal(e)))
    }

    /// The Run of `events` projected to `run_state`, read already; why its
    /// store roots are unknown otherwise.
    pub fn of(
        state: &Runs,
        events: Vec<event::Event>,
        run_state: state::RunState,
    ) -> Result<Self, String> {
        if let Err(e) = state.runner().home_roots() {
            return Err(format!("{e:#}"));
        }
        let roots = crate::application::node::transcript_mirror::transcript_locations(
            state.runner(),
            &state.repo_root,
            &events,
            &run_state,
        );
        let run_dir = run_dir(state, &run_state);
        Ok(RunTranscripts {
            events,
            run_state,
            run_dir,
            roots,
        })
    }

    /// Whether the agent of `(node_id, iter)` has background work still open
    /// by its whole transcript ([`background_work_open`]), launched since its
    /// session was last resumed. Reads the disk: off the runtime's workers.
    pub fn background_work_open(&self, node_id: &str, iter: i64) -> bool {
        let TranscriptSource::File { harness, path } = self.locate(node_id, iter) else {
            return false;
        };
        let resumed_at = attempt::session_resumed_at(&self.events, node_id, iter);
        BackgroundWorkReader::shared()
            .open(&harness, &path, resumed_at)
            .unwrap_or(false)
    }

    /// Where the transcript of `(node_id, iter)` is.
    pub fn locate(&self, node_id: &str, iter: i64) -> TranscriptSource {
        locate(
            &self.events,
            &self.run_state,
            &self.run_dir,
            node_id,
            iter,
            &self.roots,
        )
    }
}

pub(crate) fn not_found(reason: &str) -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({ "error": reason })),
    )
        .into_response()
}

pub(crate) fn internal(reason: String) -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(serde_json::json!({ "error": reason })),
    )
        .into_response()
}
