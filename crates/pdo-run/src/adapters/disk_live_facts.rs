//! What a Run's detail reads live from disk on top of its projection ([`LiveFacts`]):
//! its lines-of-code delta (`git diff --numstat`), its cost (the harnesses'
//! own files, priced by the table's disk tiers), and the run-scoped pipeline's
//! graph. Never fails: an unreadable source leaves its field as the projection
//! had it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use pdo_runner::application::reads::Reads;
use pdo_runner::application::sandboxes::{HarnessStores, TranscriptLocations};
use pdo_runner::Runner;

use crate::adapters::run_cost::{as_read_from, compute_run_cost_breakdown_cached, CostScope};
use crate::application::paths::run_scoped_pipeline_path;
use crate::application::ports::{BoxFuture, LiveFacts};
use crate::application::scheduler::frontmatter::{
    resolve_completed_frontmatter, resolve_run_variables,
};
use crate::domain::event::{edge_info_from_pipeline, node_def_from_pipeline, Event};
use crate::domain::prices::PriceTable;
use crate::domain::run_cost::loop_cost::loop_costs;
use crate::domain::run_refs;
use crate::domain::scheduler::last_verdict;
use crate::domain::state::{CostStat, LocStat, LoopCost, NodeCost, RunState};

/// The disk of this daemon's Runs.
pub struct DiskLiveFacts {
    /// The daemon's repo root: the repository of a historical Run that names
    /// none (ADR-0033).
    repo_root: PathBuf,
    /// The Runner that holds the Runs' worktrees and staged homes: it reads
    /// the run branch's diff and says where the transcripts are (CORE-387).
    runner: Arc<dyn Runner>,
}

impl DiskLiveFacts {
    pub fn new(repo_root: PathBuf, runner: Arc<dyn Runner>) -> Self {
        Self { repo_root, runner }
    }

    fn repo_root(&self, run: &RunState) -> PathBuf {
        run.target_repo
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or_else(|| self.repo_root.clone())
    }

    /// The Run's own folder (CORE-383), where its transcripts are attributed.
    fn run_dir(&self, run: &RunState) -> PathBuf {
        crate::application::paths::run_dir_with(&self.repo_root, run)
    }

    /// Where a Run's cost is read from: the transcripts (its Transcript gardé,
    /// its mirror once it no longer lives or on a provided Runner, the staged
    /// home while a sandboxed Run lives, `~/.claude/projects/` otherwise), the
    /// reported stores, and the price table of the HOST home — prices are an
    /// instance concept. Resolved per read, never cached: a price edit needs
    /// no restart (ADR-0034). HOME absent → the host root degrades; never
    /// fail a read.
    fn cost_sources(&self, run: &RunState, events: &[Event]) -> (TranscriptLocations, PriceTable) {
        (
            crate::application::node::transcript_mirror::transcript_locations(
                self.runner.as_ref(),
                &self.repo_root,
                events,
                run,
            ),
            PriceTable::load(&self.runner.host_home()),
        )
    }
}

impl DiskLiveFacts {
    /// The Run's cost, ventilated by execution and by model × effort, with
    /// the tokens the fold counted: what the instance's telemetry records once
    /// the Run ended. Reads the disk: call it off the runtime.
    pub fn cost_breakdown(
        &self,
        run: &RunState,
        events: &[Event],
    ) -> crate::domain::run_cost::RunCostBreakdown {
        let (roots, prices) = self.cost_sources(run, events);
        compute_run_cost_breakdown_cached(
            &as_read_from(events, roots.ignores_config_dirs),
            &roots.projects_root,
            &roots.stores,
            &self.run_dir(run),
            &run.run_id,
            &prices,
        )
    }
}

impl LiveFacts for DiskLiveFacts {
    fn fill<'a>(&'a self, run: &'a mut RunState, events: &'a [Event]) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            let repo_root = self.repo_root(run);
            let run_dir = self.run_dir(run);
            let (roots, prices) = self.cost_sources(run, events);
            augment_run_state_from_disk(
                self.runner.as_ref(),
                run,
                &as_read_from(events, roots.ignores_config_dirs),
                &roots.projects_root,
                &roots.stores,
                RunPlaces {
                    repo_root: &repo_root,
                    run_dir: &run_dir,
                },
                &prices,
            );
        })
    }

    fn cost<'a>(
        &'a self,
        run: &'a RunState,
        events: &'a [Event],
    ) -> BoxFuture<'a, Option<CostStat>> {
        Box::pin(async move {
            let (roots, prices) = self.cost_sources(run, events);
            compute_run_cost_breakdown_cached(
                &as_read_from(events, roots.ignores_config_dirs),
                &roots.projects_root,
                &roots.stores,
                &self.run_dir(run),
                &run.run_id,
                &prices,
            )
            .cost
        })
    }

    fn loop_costs<'a>(
        &'a self,
        run: &'a RunState,
        events: &'a [Event],
        regions: &'a [pdo_pipeline::domain::pipeline::LoopRegion],
    ) -> BoxFuture<'a, HashMap<String, LoopCost>> {
        Box::pin(async move {
            let breakdown = self.cost_breakdown(run, events);
            loop_costs(&breakdown, events, regions)
        })
    }
}

/// Parse `git diff --numstat` output into a [`LocStat`].
///
/// numstat rows are `added\tdeleted\tpath`. For **binary** files git emits `-` in
/// the count columns, so their +/- contribution is skipped but the file is still
/// counted. An empty input yields `{0, 0, 0}` — the caller distinguishes that clean
/// diff from an uncomputable one (`None`).
pub fn parse_numstat(stdout: &str) -> LocStat {
    let mut insertions = 0u64;
    let mut deletions = 0u64;
    let mut files_changed = 0u64;
    for line in stdout.lines() {
        let mut cols = line.splitn(3, '\t');
        let added = cols.next().unwrap_or("");
        let deleted = cols.next().unwrap_or("");
        // A valid numstat row has a third (path) column.
        if cols.next().is_none() {
            continue;
        }
        files_changed += 1;
        if let Ok(a) = added.parse::<u64>() {
            insertions += a;
        }
        if let Ok(d) = deleted.parse::<u64>() {
            deletions += d;
        }
    }
    LocStat {
        insertions,
        deletions,
        files_changed,
    }
}

/// The base ref for a Run's "what changed" diff: the frozen fork SHA, else the
/// recorded source branch, else `HEAD`.
///
/// The call sites use a uniform 3-dot range: because `pdo/run-<id>` is cut from
/// `fork_sha` and only gains commits on top, `merge-base(fork_sha, run) == fork_sha`,
/// so one range form is correct for all three tiers and never re-introduces the
/// wandering-HEAD defect. NB: this is the Run's fork point, NOT the per-node
/// `NodeStarted.base_sha` (ADR-0036).
pub fn run_diff_base(run_state: &RunState) -> &str {
    run_refs::fork_base(run_state)
}

/// Lines changed for a Run, with `.pdo/` excluded. `None` when the diff is
/// uncomputable (git missing, not a repo, run branch gone after cleanup) so the UI
/// renders "—"; a successful but empty diff returns `Some({0, 0, 0})`.
///
/// `base_ref` must be the Run's stable fork point, not the shared checkout's `HEAD`.
/// The **three-dot** range makes the base the merge-base, so the count stays correct
/// as `main` advances past the fork — two-dot would report later main commits as
/// deletions.
pub fn compute_run_loc(
    reads: &dyn Reads,
    repo_root: &Path,
    run_id: &str,
    base_ref: &str,
) -> Option<LocStat> {
    let range = format!("{base_ref}...pdo/run-{run_id}");
    // `.pdo/` is excluded by the Runner: gitignored here, but external target
    // repos may commit it.
    let stdout = reads.diff_numstat(repo_root, &range)?;
    Some(parse_numstat(&stdout))
}

/// Where a Run is on disk: its repository (its branch, for the LOC) and its
/// own folder (its transcripts and its pipeline, CORE-383).
pub struct RunPlaces<'a> {
    pub repo_root: &'a Path,
    pub run_dir: &'a Path,
}

pub fn augment_run_state_from_disk(
    reads: &dyn Reads,
    run_state: &mut RunState,
    events: &[Event],
    projects_root: &Path,
    stores: &HarnessStores,
    places: RunPlaces<'_>,
    prices: &PriceTable,
) {
    let RunPlaces { repo_root, run_dir } = places;
    // LOC is independent of the run YAML: the run branch lives in `repo_root`, not
    // the run dir, so a missing/unparseable YAML must not suppress an otherwise-valid
    // LOC — hence computing it before the YAML early-return below. The base is
    // resolved into an owned `String` so the immutable borrow of `run_state` ends
    // before the mutable assignment to `.loc`.
    // CORE-383: a Run sans dépôt has no branch, so no LOC.
    if !run_state.place.no_repo {
        let base = run_diff_base(run_state).to_string();
        run_state.loc = compute_run_loc(reads, repo_root, &run_state.run_id, &base);
    }
    let breakdown = compute_run_cost_breakdown_cached(
        events,
        projects_root,
        stores,
        run_dir,
        &run_state.run_id,
        prices,
    );
    run_state.cost = breakdown.cost.clone();

    let mut node_costs: HashMap<String, (NodeCost, bool)> = HashMap::new();
    for contribution in breakdown
        .contributions
        .iter()
        .filter(|contribution| contribution.scope == CostScope::Node)
    {
        let Some(node_id) = contribution.node_id.as_ref() else {
            continue;
        };
        let (cost, has_unknown) = node_costs.entry(node_id.clone()).or_insert_with(|| {
            (
                NodeCost {
                    usd: Some(0.0),
                    form: contribution.form,
                    // ANDed over the node's contributions below (#707): a node is
                    // "in dollars" only if every execution's reported cost is.
                    reported_in_usd: true,
                    partial: false,
                    unpriced_models: Vec::new(),
                    unavailable_reasons: Vec::new(),
                    executions: 0,
                    readable_executions: 0,
                },
                false,
            )
        });
        if cost.executions > 0 && cost.form != contribution.form {
            cost.form = None;
        } else if cost.executions == 0 {
            cost.form = contribution.form;
        }
        cost.reported_in_usd &= contribution.reported_in_usd;
        if let Some(usd) = contribution.usd {
            if !*has_unknown {
                cost.usd = Some(cost.usd.unwrap_or_default() + usd);
            }
        } else {
            *has_unknown = true;
            cost.usd = None;
            cost.form = None;
            cost.reported_in_usd = false;
        }
        cost.partial |= contribution.partial;
        cost.executions += contribution.executions;
        cost.readable_executions += contribution.readable_executions;
        cost.unpriced_models
            .extend(contribution.unpriced_models.iter().cloned());
        cost.unavailable_reasons
            .extend(contribution.unavailable_reasons.iter().cloned());
    }
    for (node_id, (mut cost, _)) in node_costs {
        cost.unpriced_models.sort();
        cost.unpriced_models.dedup();
        cost.unavailable_reasons.sort();
        cost.unavailable_reasons.dedup();
        if let Some(node) = run_state.nodes.get_mut(&node_id) {
            node.cost = Some(cost);
        }
    }

    let yaml_path = run_scoped_pipeline_path(run_dir);
    let Ok(yaml) = std::fs::read_to_string(&yaml_path) else {
        return;
    };
    let Ok(parse_result) = pdo_pipeline::domain::pipeline::parse_pipeline(&yaml) else {
        return;
    };
    let pipe = &parse_result.pipeline;

    run_state.node_defs = pipe.nodes.iter().map(node_def_from_pipeline).collect();
    run_state.edges = pipe.edges.iter().map(edge_info_from_pipeline).collect();

    // The Coût de boucle of each region, folded from the SAME breakdown the Run
    // total and the node costs above were read from (ADR-0058), with the
    // effective cap the scheduler applies at re-entry (`$var` resolved against
    // the Run's variables).
    run_state.loop_costs = loop_costs(&breakdown, events, &pipe.loops);
    let vars = resolve_run_variables(pipe, events);
    if run_state.awaiting_region_id.is_some() {
        let tree = crate::application::paths::shared_tree_in(run_dir, run_state.place.no_repo);
        let artifacts = tree.join(".pdo").join("artifacts");
        let fields = resolve_completed_frontmatter(pipe, run_state, &artifacts);
        run_state.awaiting_verdict = last_verdict(pipe, run_state, &fields, &vars);
    }
    // The live `set_region_max_cost` override wins, as it does at re-entry.
    let caps: Vec<(String, Option<f64>)> = pipe
        .loops
        .iter()
        .map(|region| {
            (
                region.id.clone(),
                crate::domain::scheduler::effective_region_max_cost(run_state, region, &vars),
            )
        })
        .collect();
    for (region_id, cap) in caps {
        if let Some(cost) = run_state.loop_costs.get_mut(&region_id) {
            cost.cap_usd = cap;
        }
    }
}
