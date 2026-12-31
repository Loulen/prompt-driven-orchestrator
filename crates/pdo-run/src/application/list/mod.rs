//! The reads of the Runs as a list: every Run as the list shows it
//! (`GET /runs`), the terminal ones whose disk can be reclaimed ([`reapable`]),
//! a Run's children ([`children`]) and the cost of the Runs a list shows
//! ([`costs`]). The list and the children read the Résumés de Run (ADR-0084),
//! never a Run's log.

pub mod children;
pub mod costs;
pub mod reapable;

use std::collections::HashMap;

use axum::extract::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use pdo_kernel::attributes::{AttributeFilter, AttributedList, Attributes};
use pdo_kernel::{Actor, ResourceKind};
use serde::Serialize;
use ts_rs::TS;

use crate::application::paths::{effective_repo_of, effective_repo_shown};
use crate::domain::child_awaiting;
use crate::domain::provenance::RunProvenance;
use crate::domain::run_activity::ActivitySpan;
use crate::domain::run_list_query::{archived_order_key, ArchivedScope, RunListQuery};
use crate::domain::run_root;
use crate::domain::run_summary::NodeProgress;
use crate::domain::session_run::opener::SessionOpener;
use crate::domain::session_run::scope::Sessions;
use crate::domain::state::{
    ArchiveIncomplete, PreparationFailure, RunPreparation, RunStatus, SetAside,
};
use crate::Runs;

#[derive(Serialize, TS)]
#[ts(export)]
pub struct RunListEntry {
    pub run_id: String,
    pub pipeline_name: String,
    pub status: RunStatus,
    /// Display-only "no forward progress" overlay: true when the run has no
    /// running/waiting node and a stale node, so its dot renders amber even
    /// though `status` stays `running`. Derived by `crate::domain::projection::is_stalled`
    /// into the Résumé.
    pub stalled: bool,
    pub started_at: Option<String>,
    /// When it reached its terminal status: with `started_at`, the duration
    /// the row shows.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub completed_at: Option<String>,
    /// When a Run that waited for a Runner left the queue and started (API
    /// 0.46): its start, `started_at` staying its creation.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub left_queue_at: Option<String>,
    /// Stopped while it waited for a Runner: nothing of it ever started.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub never_had_a_runner: bool,
    /// A Run en préparation (CORE-441): the Runner it is prepared on, and
    /// its phase; absent for any other Run.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub preparation: Option<RunPreparation>,
    /// Why its preparation failed (CORE-442): the Runner, the phase and the
    /// cause the Failed row says; absent for any other Run.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub preparation_failure: Option<Box<PreparationFailure>>,
    /// Why the Run ended non-green. Carried on the *list* entry so the red dot has
    /// something to say.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub failure_reason: Option<String>,
    /// Why the Run is parked `AwaitingUser` on an **incident** (ADR-0049), and its
    /// machine slug. On the list entry for the same reason as `failure_reason`.
    /// `None` for an interactive wait, which carries no incident reason.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub awaiting_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub awaiting_reason_code: Option<String>,
    /// How many started nodes the Run, past `End`, still waits for (ADR-0086):
    /// the list says why a Run that reached `End` is still `Running`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub waiting_for_started_nodes: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
    /// Provenance: the Trigger that created this Run, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub triggered_by: Option<String>,
    /// Who created the Run (API 0.8), as `RunState::created_by`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub created_by: Option<pdo_kernel::Actor>,
    /// Where it comes from, when an extension created it with a Provenance:
    /// the « External source » of its row and of the list's filter.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub provenance: Option<RunProvenance>,
    /// Provenance: the parent Run + node whose session created this Run
    /// (ADR-0064) — the key the "orchestrated" badge and the "root runs only"
    /// filter read. `None` on a root run. Mechanical: never caller-declared.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub parent_run_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub parent_node_id: Option<String>,
    /// The name and the status of the parent, when the caller may read it:
    /// the live list leaves an archived parent out (CORE-377), its child's
    /// row still names and links it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub parent_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub parent_status: Option<RunStatus>,
    /// The Run at the top of its chain of parents, the one a person launched
    /// (`crate::domain::run_root`); `None` on a root run. Climbs through the
    /// parents the Actor may not read: the browser's Portée d'alerte judges a
    /// descendant by its root.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub root_run_id: Option<String>,
    /// When it was archived (CONTEXT.md « Archivés à la demande »): the date
    /// the section Archived sorts on and shows; absent for a Run not archived.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub archived_at: Option<String>,
    /// The status it ended on before it was archived: what its row draws in
    /// the section Archived. Absent for a Run not archived, or archived live.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub archived_from: Option<RunStatus>,
    /// Its Archivage incomplet: why its teardown left folders on the disk,
    /// which, and their size. Absent for any other Run.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub archive_incomplete: Option<Box<ArchiveIncomplete>>,
    /// Resolved target repo for "group by project": the run's `target_repo`, or
    /// the daemon's `repo_root` when unset. Only runs predating the hardened
    /// create boundary (ADR-0033) can be unset — this is a READ, so keep the
    /// fallback forever. Empty for a Run sans dépôt (CORE-383): no repository.
    pub effective_repo: String,
    /// It runs in a container, where its shell opens; absent for a Run on the
    /// machine.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub sandboxed: bool,
    /// The Projet the Run was launched in (ADR-0087): the group the list
    /// ranks it under. Absent for a Run launched in no Projet.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub project_id: Option<String>,
    /// The instant of its last activity, and its spans of activity, oldest
    /// first: what the date filter of the list reads (« Active » mode).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub last_activity_at: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<ActivitySpan>>", optional)]
    pub activity: Vec<ActivitySpan>,
    /// Its working nodes, in the pipeline's order, with their status: the
    /// progress the row draws.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<NodeProgress>>", optional)]
    pub nodes: Vec<NodeProgress>,
    /// The entity attributes the extensions stamped on it (CONTEXT.md §
    /// *Extensions*); absent when none.
    #[serde(skip_serializing_if = "Attributes::is_empty")]
    #[ts(as = "Option<Attributes>", optional)]
    pub attributes: Attributes,
    /// A waiting Run's place in the queue (API 0.46), `1` for the next to
    /// leave it, counted over every Run; absent for any other Run.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub queue_rank: Option<u32>,
    /// A Run set aside (ADR-0133): where its Reprise stands, with its place
    /// among the Runs that wait for a Runner to resume. Absent for any other.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub set_aside: Option<Box<SetAside>>,
    /// What opened it, for a Run de session (`?sessions=shown` or `only`):
    /// what its row says in place of a Pipeline. Absent for any other Run.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub session: Option<SessionOpener>,
}

/// The header of `GET /runs` that gives how many Runs the query keeps, before
/// its page: the section Archived counts its Runs and pages them with it.
pub const TOTAL_COUNT_HEADER: &str = "x-total-count";

/// The header of `GET /runs` that gives how many of the Runs the query keeps,
/// before its page, are an Archivage incomplet: the header of the section
/// Archived counts them, folded or not.
pub const ARCHIVE_INCOMPLETE_COUNT_HEADER: &str = "x-archive-incomplete-count";

/// The filters of `GET /runs` the extensions' attributes hold: the Runs'
/// (`attr.<key>`, `runs/filter`) and their Projet's (`project_attr.<key>`,
/// `projects/filter`).
#[derive(Debug, Clone, Default)]
pub struct AttributeFilters {
    pub run: AttributeFilter,
    pub project: AttributeFilter,
}

impl AttributeFilters {
    /// The filters of a query string's decoded pairs.
    pub fn from_pairs(pairs: &[(String, String)]) -> Self {
        let project = pairs
            .iter()
            .filter_map(|(k, v)| k.strip_prefix("project_").map(|k| (k, v.as_str())));
        Self {
            project: AttributeFilter::from_pairs(project),
            run: AttributeFilter::from_pairs(pairs.iter().map(|(k, v)| (k.as_str(), v.as_str()))),
        }
    }
}

impl Runs {
    /// `GET /runs`: the Runs `actor` may read (CORE-5) that `query` asks for
    /// (its section, its filter, its search) and that carry the attributes
    /// `filters` ask for, as the list shows them, with their attributes. Read
    /// from the Résumés (ADR-0084). The archived Runs alone come the most
    /// recently archived first, the others the newest first; then the page,
    /// and the number of Runs before it in [`TOTAL_COUNT_HEADER`].
    pub async fn list_runs(
        &self,
        actor: &Actor,
        query: &RunListQuery,
        filters: AttributeFilters,
    ) -> Response {
        let mut summaries = match self.store().summaries(Sessions::Shown).await {
            Ok(summaries) => summaries,
            Err(e) => {
                return (StatusCode::INTERNAL_SERVER_ERROR, format!("error: {e}")).into_response();
            }
        };
        // #588 / ADR-0069 §4: a child awaiting its user lifts its parent on read.
        child_awaiting::overlay(&mut summaries);
        // API 0.46: the queue of the waiting Runs, over every Run.
        let mut ranks = crate::application::run_queue::queue_ranks(&summaries);
        let mut resume_ranks = crate::application::set_aside::resume_ranks(&summaries);
        // Over every Run, before the reads the Actor may not see are dropped.
        let mut roots = run_root::root_run_ids(
            summaries
                .iter()
                .map(|s| (s.run_id.as_str(), s.parent_run_id.as_deref())),
        );
        self.readable(actor).retain(&mut summaries).await;
        // The parents the rows name, among the Runs the caller may read.
        let parents: HashMap<String, (Option<String>, RunStatus)> = summaries
            .iter()
            .map(|s| (s.run_id.clone(), (s.name.clone(), s.status.clone())))
            .collect();
        let attributed =
            AttributedList::read(self.extensions(), ResourceKind::Run, filters.run).await;
        summaries.retain(|summary| {
            attributed.keeps(&summary.run_id)
                && query.keeps(
                    summary,
                    &effective_repo_of(self, summary.target_repo.as_deref()).to_string_lossy(),
                )
        });
        if !filters.project.is_empty() {
            let projects =
                AttributedList::read(self.extensions(), ResourceKind::Project, filters.project)
                    .await;
            summaries.retain(|s| s.project_id.as_deref().is_some_and(|p| projects.keeps(p)));
        }
        if query.archived == ArchivedScope::Only {
            // Stable: the Runs archived at the same instant keep the newest first.
            summaries.sort_by_key(|s| std::cmp::Reverse(archived_order_key(s)));
        }
        let total = summaries.len();
        let incomplete = summaries
            .iter()
            .filter(|s| s.archive_incomplete.is_some())
            .count();
        let page = summaries
            .into_iter()
            .skip(query.offset)
            .take(query.limit.unwrap_or(usize::MAX));

        let runs: Vec<RunListEntry> = page
            .map(|summary| {
                // CORE-383: a Run sans dépôt is grouped under no repository.
                let effective_repo =
                    effective_repo_shown(self, summary.no_repo, summary.target_repo.as_deref());
                let attributes = attributed.of(&summary.run_id);
                let root_run_id = roots
                    .remove(&summary.run_id)
                    .filter(|root| *root != summary.run_id);
                let parent = summary
                    .parent_run_id
                    .as_ref()
                    .and_then(|id| parents.get(id))
                    .cloned();
                let (parent_name, parent_status) = match parent {
                    Some((name, status)) => (name, Some(status)),
                    None => (None, None),
                };
                let mut set_aside = summary.set_aside.filter(|_| summary.status.is_live());
                if let Some(aside) = set_aside.as_mut() {
                    aside.queue_rank = resume_ranks.remove(&summary.run_id);
                }
                RunListEntry {
                    set_aside,
                    queue_rank: ranks.remove(&summary.run_id),
                    run_id: summary.run_id,
                    pipeline_name: summary.pipeline_name,
                    status: summary.status,
                    stalled: summary.stalled,
                    started_at: summary.started_at,
                    completed_at: summary.completed_at,
                    left_queue_at: summary.left_queue_at,
                    never_had_a_runner: summary.never_had_a_runner,
                    preparation: summary.preparation,
                    preparation_failure: summary.preparation_failure,
                    failure_reason: summary.failure_reason,
                    awaiting_reason: summary.awaiting_reason,
                    awaiting_reason_code: summary.awaiting_reason_code,
                    waiting_for_started_nodes: summary.waiting_for_started_nodes,
                    name: summary.name,
                    triggered_by: summary.triggered_by,
                    created_by: summary.created_by,
                    provenance: summary.provenance,
                    parent_run_id: summary.parent_run_id,
                    parent_node_id: summary.parent_node_id,
                    parent_name,
                    parent_status,
                    root_run_id,
                    archived_at: summary.archived_at,
                    archived_from: summary.archived_from,
                    archive_incomplete: summary.archive_incomplete,
                    effective_repo,
                    sandboxed: summary.sandboxed,
                    project_id: summary.project_id,
                    last_activity_at: summary.last_activity_at,
                    activity: summary.activity,
                    nodes: summary.nodes,
                    attributes,
                    session: summary.session,
                }
            })
            .collect();

        let counts = [
            (TOTAL_COUNT_HEADER, total.to_string()),
            (ARCHIVE_INCOMPLETE_COUNT_HEADER, incomplete.to_string()),
        ];
        (counts, Json(runs)).into_response()
    }
}
