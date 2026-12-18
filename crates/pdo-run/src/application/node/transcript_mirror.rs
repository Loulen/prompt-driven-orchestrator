//! The **Miroir des transcripts** of a Run on the embedded Runner (ADR draft
//! « l'archivage garde le Transcript », decision 1): the conversations of
//! the Run, copied from where their harness wrote them into its mirror once
//! a Tentative ended (its session reaped), at its archive, and before a read
//! of the Run once it is no longer live. Every conversation of the Run goes,
//! not the reaped one alone: what an earlier copy missed (the daemon stopped,
//! a Run started before the mirror existed, a Pipeline Manager that talked
//! on) is caught up, and a copy already made is not rewritten. A Run on a
//! provided Runner is left to its Runner, which fills its mirror itself.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use pdo_runner::application::sandboxes::{MirrorRequest, TranscriptLocations};
use pdo_runner::application::Runner;
use pdo_runner::domain::contract::ConversationQuery;
use tracing::{debug, warn};

use crate::adapters::run_cost::node_claude_root;
use crate::application::node::transcript::lookup;
use crate::application::paths::{
    effective_repo_root_with, kept_or_mirrored_transcripts, run_dir_with,
};
use crate::application::ports::EventStore;
use crate::domain::event::{Event, EventKind};
use crate::domain::state::{RunState, RunStatus};
use crate::Runs;

/// How long after a reap the conversations are copied again: what the
/// harness writes as its processes exit (`pi`'s aborted message) goes too.
const AFTER_EXIT: Duration = Duration::from_secs(2);

/// Where the transcripts of `run` are read, its `events` read and
/// `daemon_root` the daemon's root: its Transcript gardé or its mirror
/// ([`kept_or_mirrored_transcripts`]), else where its Runner says (the
/// staged home of a live sandboxed Run, the host stores, the mirror of a Run
/// on a provided Runner). A Run on the embedded Runner that no longer lives
/// has its mirror caught up first: what its harness wrote since the last
/// copy is read too.
pub fn transcript_locations(
    runner: &dyn Runner,
    daemon_root: &Path,
    events: &[Event],
    run: &RunState,
) -> TranscriptLocations {
    if !run.status.is_live() && run.status != RunStatus::Archived {
        mirror_conversations(runner, daemon_root, events, run);
    }
    // The durable store is under the daemon's home root, which every Runner's
    // `host_home` is (the embedded one's; a provided one delegates to it): the
    // reads stay where `Runs::durable_run_dir` writes.
    let home = Some(runner.host_home()).filter(|home| !home.as_os_str().is_empty());
    kept_or_mirrored_transcripts(
        home.as_deref(),
        &effective_repo_root_with(daemon_root, run),
        run,
    )
    .unwrap_or_else(|| runner.transcript_locations(&run.run_id, !run.sandbox.is_off()))
}

/// Once the session of a Tentative of `run_id` was reaped, copy the Run's
/// conversations into its mirror, in the background: now, then once its
/// processes had the time to exit. Nothing for a Run on a provided Runner,
/// nor outside a tokio runtime.
pub fn mirror_after_reap(state: &Runs, run_id: &str) {
    if state.runners().provided_for(run_id).is_some() {
        return;
    }
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return;
    };
    let (store, runner, daemon_root, run_id) = (
        state.store.clone(),
        state.runner_link().runner().clone(),
        state.repo_root.clone(),
        run_id.to_string(),
    );
    runtime.spawn(async move {
        mirror_run(store.as_ref(), &runner, &daemon_root, &run_id).await;
        tokio::time::sleep(AFTER_EXIT).await;
        mirror_run(store.as_ref(), &runner, &daemon_root, &run_id).await;
    });
}

/// Copy the conversations of `run_id` into its mirror, read from its log;
/// nothing for an archived Run (its mirror is kept, then removed).
async fn mirror_run(
    store: &dyn EventStore,
    runner: &Arc<dyn Runner>,
    daemon_root: &Path,
    run_id: &str,
) {
    let events = match store.events(run_id).await {
        Ok(events) => events,
        Err(e) => {
            warn!("run {run_id}: its log is unreadable, its transcripts not mirrored: {e:#}");
            return;
        }
    };
    let Some(run) = crate::domain::projection::project(&events) else {
        return;
    };
    if run.status == RunStatus::Archived {
        return;
    }
    let (runner, daemon_root) = (runner.clone(), daemon_root.to_path_buf());
    let copied = tokio::task::spawn_blocking(move || {
        mirror_conversations(runner.as_ref(), &daemon_root, &events, &run)
    })
    .await;
    if let Err(e) = copied {
        warn!("run {run_id}: the copy of its transcripts stopped: {e}");
    }
}

/// Copy every conversation of `run` its `events` name into its mirror, from
/// where its harness wrote it, through its Runner: the files written. Reads
/// and writes the disk.
pub fn mirror_conversations(
    runner: &dyn Runner,
    daemon_root: &Path,
    events: &[Event],
    run: &RunState,
) -> usize {
    if run.affectation.runner.is_some() {
        return 0;
    }
    let run_dir = run_dir_with(daemon_root, run);
    let sessions = tentatives(events)
        .into_iter()
        .flat_map(|(node_id, iter)| conversations_of(events, run, &run_dir, &node_id, iter))
        .collect();
    let request = MirrorRequest {
        run_id: run.run_id.clone(),
        sandboxed: !run.sandbox.is_off(),
        repo_root: effective_repo_root_with(daemon_root, run),
        claude_roots: claude_roots(events),
        sessions,
        run_dir,
    };
    match runner.mirror_conversations(&request) {
        Ok(written) => {
            if written > 0 {
                debug!("run {}: {written} transcript file(s) mirrored", run.run_id);
            }
            written
        }
        Err(e) => {
            warn!(
                "run {}: its transcripts are not all mirrored: {e:#}",
                run.run_id
            );
            0
        }
    }
}

/// Every `(node, iter)` a `NodeStarted` launched, once each.
fn tentatives(events: &[Event]) -> BTreeSet<(String, i64)> {
    events
        .iter()
        .filter(|e| e.kind == EventKind::NodeStarted)
        .filter_map(|e| Some((e.node_id.clone()?, e.iter?)))
        .collect()
}

/// The `projects/` roots of the `CLAUDE_CONFIG_DIR` the launches were given.
fn claude_roots(events: &[Event]) -> Vec<std::path::PathBuf> {
    let mut roots = Vec::new();
    for root in events.iter().filter_map(node_claude_root) {
        if !roots.contains(&root) {
            roots.push(root);
        }
    }
    roots
}

/// The conversations of `(node_id, iter)`, one per launch that pinned a
/// session, as the transcript of the node reads them: none for a node that
/// runs no agent or a harness PDO reads no transcript of. A Tentative
/// relaunched (restart, recover) has had several sessions: each is copied,
/// so the cost and the Stats of its earlier ones stay readable.
fn conversations_of(
    events: &[Event],
    run: &RunState,
    run_dir: &Path,
    node_id: &str,
    iter: i64,
) -> Vec<ConversationQuery> {
    let Ok(wanted) = lookup(events, run, run_dir, node_id, iter) else {
        return Vec::new();
    };
    let mut seen = BTreeSet::new();
    events
        .iter()
        .filter(|e| {
            e.kind == EventKind::NodeStarted
                && e.node_id.as_deref() == Some(node_id)
                && e.iter == Some(iter)
        })
        .filter_map(|e| {
            let payload = e.payload.as_ref()?;
            let session_id = payload
                .get("session_id")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())?;
            seen.insert(session_id.to_string()).then_some(())?;
            let harness = payload
                .get("harness")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map_or_else(|| wanted.harness.clone(), str::to_string);
            pdo_harness::probes::can_read_transcript(&harness).then_some(())?;
            Some(ConversationQuery {
                run_id: run.run_id.clone(),
                harness,
                working_dir: wanted.working_dir.clone(),
                claude_root: node_claude_root(e),
                session_id: Some(session_id.to_string()),
            })
        })
        .collect()
}
