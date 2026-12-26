//! Canonical input resolution (#194 / #210 / #353 / #370).
//!
//! THE single rule deciding which upstream iteration a consumer NodeRun reads
//! its inputs from: **the latest iteration of the source node that
//! Completed**. Artifacts written by failed iterations stay on disk (forensic
//! value) but are never resolvable as inputs; a feeder that only ever ran at
//! iter 1 keeps serving its iter-1 artifact to consumers at any lap — it is
//! never dragged into a loop lap (#195/#199).
//!
//! The inspector's `/io` view of an iteration that already ended is the one
//! departure: it reads the laps completed when that iteration started
//! ([`resolved_iters_as_of`]), what it read then, not what completed since.
//!
//! [`resolve_consumer_inputs`] is the single edge-walk that turns a consumer's
//! incoming edges into concrete Blackboard paths, with that iteration decision
//! baked in. Every production resolution path projects over it — none walks the
//! edges itself (#370):
//! - `prompt_augmenter::resolve_input_paths` (spawn-time preamble + script env),
//! - `node_primitives::resolve_inputs` (manual `start_node` forensic payload),
//! - `node_io_resolver::resolve` (the inspector `/io` endpoint + `node_done`).
//!
//! Which incoming sources delivered nothing (pruned, not run yet, or ran but
//! their edge did not fire) is [`crate::domain::input_absence`], re-exported
//! here.
//!
//! This is a pure module: it takes the pre-resolved iteration maps (built by
//! [`resolved_source_iters`] / [`resolved_repeated_iters`] from a `RunState`)
//! rather than a `RunState` itself, so `prompt_augmenter` — which is pure and
//! cannot hold a `RunState` — shares the exact same walk. Callers holding a
//! `RunState` build the two maps first.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Which sources delivered nothing to a consumer lives in its own module.
pub use crate::domain::input_absence::{absent_sources, Absence, Routing};
use crate::domain::state::RunState;
use pdo_pipeline::domain::pipeline::{EdgeDef, PipelineDef};

/// The iteration of `source_node_id` whose artifacts a consumer should read.
///
/// Picks the highest iteration recorded as `Completed` for the source —
/// skipping failed/stopped iterations, whose artifacts are quarantined from
/// resolution. Falls back to the source's head `iter` when its head status is
/// `Completed` but no per-iteration history exists (legacy states), and to
/// `consumer_iter` when the source has no completed iteration at all (the
/// path then points where the artifact will appear, preserving the previous
/// positional behavior for overrides/injection flows).
pub fn source_iter(run_state: &RunState, source_node_id: &str, consumer_iter: i64) -> i64 {
    run_state
        .latest_completed_iter(source_node_id)
        .unwrap_or(consumer_iter)
}

/// Resolves, for one consumer node, the source iteration of every incoming
/// edge: a map `source node id -> iter to read`. One entry per distinct
/// source feeding `node_id`.
pub fn resolved_source_iters(
    pipeline: &PipelineDef,
    run_state: &RunState,
    node_id: &str,
    consumer_iter: i64,
) -> HashMap<String, i64> {
    pipeline
        .edges
        .iter()
        .filter(|e| e.target.node == node_id)
        .map(|e| {
            (
                e.source.node.clone(),
                source_iter(run_state, &e.source.node, consumer_iter),
            )
        })
        .collect()
}

/// Does `edge` hand its consumer **every** completed lap of its source, rather
/// than the latest one? A `repeated` edge does (#353), and so does the exit of
/// a `kind: collection` region (member → non-member, ADR-0082): the node
/// downstream of the region converges on every lap, one artifact per item, in
/// item order (lap `n` works item `n`).
pub fn pools_every_lap(pipeline: &PipelineDef, edge: &EdgeDef) -> bool {
    edge.repeated
        || crate::domain::loop_region::collection_region_for_member(pipeline, &edge.source.node)
            .is_some_and(|region| !region.members.contains(&edge.target.node))
}

/// For one consumer node, the set of completed source iterations of every
/// pooled incoming edge ([`pools_every_lap`]): `source node id -> completed
/// iters (asc)` (#353).
///
/// The set-valued twin of [`resolved_source_iters`], for `repeated`/pooled
/// inputs that accumulate one artifact per completed source lap. Only
/// `repeated` edges are included (non-repeated inputs resolve via
/// [`resolved_source_iters`]). Keyed by source node id, consistent with that
/// map. Delegates to [`RunState::completed_iters`] — the single authority; the
/// disk is never scanned for iterations, only read at the blessed ones. A
/// source with no completed iteration maps to an empty `Vec` (the pool is
/// empty — never a raw `iter-*` glob, which cannot exclude a failed iter).
pub fn resolved_repeated_iters(
    pipeline: &PipelineDef,
    run_state: &RunState,
    node_id: &str,
) -> HashMap<String, Vec<i64>> {
    pipeline
        .edges
        .iter()
        .filter(|e| e.target.node == node_id && pools_every_lap(pipeline, e))
        .map(|e| {
            let mut iters = run_state.completed_iters(&e.source.node);
            iters.sort_unstable();
            iters.dedup();
            (e.source.node.clone(), iters)
        })
        .collect()
}

/// When the iteration `iter` of `node_id`, once it ended, read its inputs: when
/// it started (its end when the projection lost its start). `None` while it
/// runs, or when the projection says neither. The latest entry of the lap
/// counts (a same-lap re-spawn re-poses it).
fn iteration_read_at(
    run_state: &RunState,
    node_id: &str,
    iter: i64,
) -> Option<chrono::DateTime<chrono::Utc>> {
    let lap = run_state
        .nodes
        .get(node_id)?
        .iterations
        .iter()
        .rev()
        .find(|i| i.iter == iter)?;
    let ended = lap.completed_at.as_deref()?;
    let at = lap.started_at.as_deref().unwrap_or(ended);
    chrono::DateTime::parse_from_rfc3339(at)
        .ok()
        .map(|dt| dt.with_timezone(&chrono::Utc))
}

/// The completed iterations of `source` (asc) that had settled by `read_at`.
/// An iteration whose end the projection does not record is kept.
fn completed_iters_by(
    run_state: &RunState,
    source: &str,
    read_at: chrono::DateTime<chrono::Utc>,
) -> Vec<i64> {
    let mut iters: Vec<i64> = run_state
        .completed_laps(source)
        .filter(|it| {
            it.completed_at
                .as_deref()
                .and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
                .is_none_or(|at| at.with_timezone(&chrono::Utc) <= read_at)
        })
        .map(|it| it.iter)
        .collect();
    iters.sort_unstable();
    iters.dedup();
    iters
}

/// [`resolved_source_iters`] and [`resolved_repeated_iters`] as the inspector
/// shows an iteration of `node_id` that already ended (the Mode Chat's Files
/// follow the section on screen, CORE-489): the sources' laps that had
/// completed when that iteration started and read its inputs, not the ones
/// completed since. A Reviewer's lap 1 read the Builder's lap 1, even once the
/// Builder ran lap 2. An iteration still running, or with no recorded end,
/// resolves as the latest; so does a source with no lap completed by then.
pub fn resolved_iters_as_of(
    pipeline: &PipelineDef,
    run_state: &RunState,
    node_id: &str,
    consumer_iter: i64,
) -> (HashMap<String, i64>, HashMap<String, Vec<i64>>) {
    let mut single = resolved_source_iters(pipeline, run_state, node_id, consumer_iter);
    let mut pooled = resolved_repeated_iters(pipeline, run_state, node_id);
    let Some(read_at) = iteration_read_at(run_state, node_id, consumer_iter) else {
        return (single, pooled);
    };
    for (source, iter) in single.iter_mut() {
        if let Some(last) = completed_iters_by(run_state, source, read_at).last() {
            *iter = *last;
        }
    }
    for (source, iters) in pooled.iter_mut() {
        let by = completed_iters_by(run_state, source, read_at);
        if !by.is_empty() {
            *iters = by;
        }
    }
    (single, pooled)
}

/// One consumer input, fully resolved to concrete Blackboard path(s).
///
/// The neutral shape all three consumers project over (#370): the inspector
/// adds `FileInfo`/frontmatter + a disk stat, the preamble adds prose and reads
/// `from_start`, the forensic payload flattens `paths` to a `\n`-joined string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedInput {
    /// The consumer-side (target) port this input feeds.
    pub port: String,
    /// The upstream node the input comes from.
    pub source_node: String,
    /// True when the source is the Start node — the input is the run's user
    /// prompt (`_input/output.md`), not a per-iteration artifact.
    pub from_start: bool,
    /// True when the edge accumulates across iterations (#149 / #353), or is
    /// the exit of a collection region (every lap, [`pools_every_lap`]).
    pub repeated: bool,
    /// True when the source port is a `files` output: each path is then the
    /// port folder, with every file the source dropped in it, not an
    /// `output.md`.
    pub folder: bool,
    /// The concrete resolved path(s): exactly one for a single wire or a
    /// Start-sourced prompt; one per COMPLETED source iteration for a
    /// `repeated`/pooled input (empty when the source has completed none —
    /// never a raw `iter-*` glob).
    pub paths: Vec<PathBuf>,
}

/// THE single edge-walk turning a consumer's incoming edges into concrete input
/// paths, with the iteration decision delegated to [`source_iter`] /
/// completed-iters (#194 / #210 / #353). One [`ResolvedInput`] per CARRIED PORT
/// of each incoming edge — one per edge for the single-port form every pre-#843
/// pipeline uses, one per port for a multi-port edge (ADR-0073: one edge, one
/// firing, one emergent input per carried port) — in edge-declaration then
/// port-declaration order; pooling of same-named inputs is a projection concern
/// left to each consumer.
///
/// Pure: it consumes the pre-resolved iteration maps — `source_iters` from
/// [`resolved_source_iters`] (covers every incoming edge) and `repeated_iters`
/// from [`resolved_repeated_iters`] (repeated edges only). A non-repeated source
/// absent from `source_iters` falls back to `consumer_iter` (positional), the
/// same fallback [`source_iter`] applies for override/injection flows; a
/// repeated source absent from `repeated_iters` pools nothing.
pub fn resolve_consumer_inputs(
    pipeline: &PipelineDef,
    artifacts_dir: &Path,
    node_id: &str,
    consumer_iter: i64,
    source_iters: &HashMap<String, i64>,
    repeated_iters: &HashMap<String, Vec<i64>>,
) -> Vec<ResolvedInput> {
    pipeline
        .edges
        .iter()
        .filter(|e| e.target.node == node_id)
        .flat_map(|edge| {
            let source_node = &edge.source.node;
            // A Start-sourced edge reads the run's user prompt (`_input`), never
            // a per-iteration artifact — the canonical rule `prompt_augmenter`
            // has always applied; unified here so every consumer agrees (#370).
            let from_start = pipeline.nodes.iter().any(|n| {
                n.id == *source_node
                    && n.node_type == pdo_pipeline::domain::pipeline::NodeType::Start
            });

            let repeated = pools_every_lap(pipeline, edge);
            edge.emergent_inputs()
                .into_iter()
                .map(|(source_port, input_name)| {
                    let folder = !from_start && is_files_port(pipeline, source_node, &source_port);
                    let consumed = |n: i64| {
                        if folder {
                            crate::domain::blackboard::port_dir(
                                artifacts_dir,
                                source_node,
                                n,
                                &source_port,
                            )
                        } else {
                            crate::domain::blackboard::artifact_path(
                                artifacts_dir,
                                source_node,
                                n,
                                &source_port,
                            )
                        }
                    };
                    let paths = if from_start {
                        vec![crate::domain::blackboard::input_path(artifacts_dir)]
                    } else if repeated {
                        // #353: one concrete path per COMPLETED source iteration.
                        repeated_iters
                            .get(source_node.as_str())
                            .map(|iters| iters.iter().map(|&n| consumed(n)).collect())
                            .unwrap_or_default()
                    } else {
                        // #194 / #370: the source's latest COMPLETED iteration, never
                        // the consumer's positional `iter` (which a cross-iteration or
                        // external feeder never produced).
                        let it = source_iters
                            .get(source_node.as_str())
                            .copied()
                            .unwrap_or(consumer_iter);
                        vec![consumed(it)]
                    };

                    ResolvedInput {
                        port: input_name,
                        source_node: source_node.clone(),
                        from_start,
                        repeated,
                        folder,
                        paths,
                    }
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Whether `node_id` declares `port` as a `files` output: its consumers then
/// read the port folder.
fn is_files_port(pipeline: &PipelineDef, node_id: &str, port: &str) -> bool {
    pipeline
        .nodes
        .iter()
        .find(|n| n.id == node_id)
        .and_then(|n| n.outputs.iter().find(|p| p.name == port))
        .is_some_and(|p| p.port_type == pdo_pipeline::domain::pipeline::PortType::Files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{graph_text, journal};
    use pretty_assertions::assert_str_eq;

    /// What lap `iter` of `node` reads: a line per input, then the sources that gave nothing.
    fn reads(graph: &str, events: &str, node: &str, iter: i64) -> String {
        let file = graph_text::pipeline(graph).to_string();
        let pipeline = pdo_pipeline::domain::pipeline::parse_pipeline(&file)
            .unwrap()
            .pipeline;
        let run = journal::run(&format!("> run_started\n{events}"));
        let (latest, every) = resolved_iters_as_of(&pipeline, &run, node, iter);
        let inputs = resolve_consumer_inputs(&pipeline, Path::new(""), node, iter, &latest, &every);
        let mut lines: Vec<_> = inputs
            .iter()
            .map(|input| {
                let paths = input.paths.iter().map(|p| p.display().to_string());
                let marks = [
                    (input.from_start, " (prompt)"),
                    (input.repeated, " (every lap)"),
                    (input.folder, " (folder)"),
                ];
                let marks = marks.iter().filter(|(on, _)| *on).map(|(_, mark)| *mark);
                let (port, source) = (&input.port, &input.source_node);
                let paths = paths.collect::<Vec<_>>().join(", ");
                format!("{port} <- {source}{}: {paths}", marks.collect::<String>())
            })
            .collect();
        // Every edge that has no clause fired: `input_absence.rs` tests the others.
        let routing = Routing {
            source_iters: &latest,
            frontmatter_by_node: &HashMap::new(),
            vars: &HashMap::new(),
        };
        let mut absent: Vec<_> = absent_sources(&pipeline, &run, node, iter, &routing)
            .into_iter()
            .map(|(source, why)| format!("{source}: {why:?}"))
            .collect();
        absent.sort();
        lines.append(&mut absent);
        lines.join("\n")
    }

    /// The latest lap a source completed, in the order of the edges, whatever lap reads it.
    #[test]
    fn what_a_node_reads() {
        const GRAPH: &str = r#"
start -> work
gen.out+dump -> work
lap -> work.log
gen.dump -> work.all repeated
lap -> work.laps repeated
other -> work
work -> end
gen.out+dump -> sum repeated
sum -> end
node {"id": "gen", "outputs": [{"name": "out"}, {"name": "dump", "port_type": "files"}]}
"#;
        assert_str_eq!(
            reads(GRAPH, "", "work", 2),
            r#"in <- start (prompt): _input/output.md
out <- gen: gen/iter-2/out/output.md
dump <- gen (folder): gen/iter-2/dump
log <- lap: lap/iter-2/out/output.md
all <- gen (every lap) (folder): 
laps <- lap (every lap): 
in <- other: other/iter-2/out/output.md
gen: NotYet
lap: NotYet
other: NotYet"#
        );
        // Laps that failed, were stopped or still run give nothing; one skipped by hand does.
        let laps = "> node_started gen#1\n> node_completed gen#1\n> node_started gen#2\n> node_failed gen#2
> node_completed lap#1 {\"skipped\": true, \"source\": \"skip_node\"}
> node_started lap#2\n> node_completed lap#2\n> node_started lap#3\n> node_failed lap#3
> node_started lap#4\n> node_completed lap#4\n> node_started lap#5
> node_completed other#1 {\"skipped\": true, \"source\": \"auto_skip_unreachable\"}";
        assert_str_eq!(
            reads(GRAPH, laps, "work", 7),
            r#"in <- start (prompt): _input/output.md
out <- gen: gen/iter-1/out/output.md
dump <- gen (folder): gen/iter-1/dump
log <- lap: lap/iter-4/out/output.md
all <- gen (every lap) (folder): gen/iter-1/dump
laps <- lap (every lap): lap/iter-1/out/output.md, lap/iter-2/out/output.md, lap/iter-4/out/output.md
in <- other: other/iter-1/out/output.md
other: NotTaken"#
        );
        // Every lap of each port of one edge.
        let two = "> node_started gen#1\n> node_completed gen#1\n> node_started gen#2\n> node_completed gen#2";
        assert_str_eq!(
            reads(GRAPH, two, "sum", 1),
            r#"out <- gen (every lap): gen/iter-1/out/output.md, gen/iter-2/out/output.md
dump <- gen (every lap) (folder): gen/iter-1/dump, gen/iter-2/dump"#
        );
    }

    /// A lap a Retry plays again reads what was completed before it (CORE-643): the lap before, or every
    /// lap before on a repeated edge. A node that feeds itself too.
    #[test]
    fn what_a_lap_played_again_reads() {
        const GRAPH: &str = "
start -> build
check -> build
build -> check
build -> check.all repeated
self -> self
check -> end
";
        let laps = |node: &str, count: i64| {
            let lap = |i| format!("> node_started {node}#{i}\n> node_completed {node}#{i}\n");
            (1..=count).map(lap).collect::<String>()
        };
        let again =
            |node: &str, lap: i64| format!("> node_invalidated {node} {{\"from_lap\": {lap}}}\n");
        let retried = laps("build", 3) + &again("build", 3);
        assert_str_eq!(
            reads(GRAPH, &retried, "check", 3),
            r#"in <- build: build/iter-2/out/output.md
all <- build (every lap): build/iter-1/out/output.md, build/iter-2/out/output.md"#
        );
        let fed_by_itself = laps("self", 1) + "> node_started self#2\n> node_stopped self#2\n";
        let fed_by_itself = fed_by_itself + &again("self", 2) + "> node_started self#2";
        assert_str_eq!(
            reads(GRAPH, &fed_by_itself, "self", 2),
            r#"in <- self: self/iter-1/out/output.md"#
        );
        // Once `check` has ended lap 2 it still shows the lap it had read, not the one built since.
        let built_since = laps("build", 1) + &again("build", 2) + &laps("check", 2);
        let built_since = built_since + "> node_started build#2\n> node_completed build#2";
        assert_str_eq!(
            reads(GRAPH, &built_since, "check", 2),
            r#"in <- build: build/iter-1/out/output.md
all <- build (every lap): build/iter-1/out/output.md"#
        );
    }

    /// After a collection, every item, in the order of the items.
    #[test]
    fn what_a_node_after_a_collection_reads() {
        const GRAPH: &str = r#"
start -> list
list -> item
item -> join
join -> end
loop {"id": "fan", "kind": "collection", "members": ["item"], "over": "items"}
"#;
        let done = "> node_started item#2\n> node_completed item#2\n> node_started item#1\n> node_completed item#1";
        assert_str_eq!(
            reads(GRAPH, done, "join", 1),
            "in <- item (every lap): item/iter-1/out/output.md, item/iter-2/out/output.md"
        );
        assert_str_eq!(
            reads(
                GRAPH,
                "> node_started list#1\n> node_completed list#1",
                "item",
                2
            ),
            "in <- list: list/iter-1/out/output.md"
        );
    }

    /// A lap that ended still shows what it read: the laps completed when it started (CORE-489).
    #[test]
    fn what_a_lap_that_ended_had_read() {
        const GRAPH: &str =
            "\nstart -> build\nbuild -> check\nbuild -> check.all repeated\ncheck -> end\n";
        let laps = "> node_started build#1\n> node_completed build#1\n> node_started check#1\n> node_completed check#1
> node_started build#2\n> node_completed build#2\n> node_started check#2\n> node_started build#3\n> node_completed build#3";
        for (events, lap, expected) in [
            (laps.to_string(), 1, "in <- build: build/iter-1/out/output.md\nall <- build (every lap): build/iter-1/out/output.md"),
            // Still running: the latest.
            (laps.to_string(), 2, "in <- build: build/iter-3/out/output.md\nall <- build (every lap): build/iter-1/out/output.md, build/iter-2/out/output.md, build/iter-3/out/output.md"),
            (format!("{laps}\n> node_completed check#2"), 2, "in <- build: build/iter-2/out/output.md\nall <- build (every lap): build/iter-1/out/output.md, build/iter-2/out/output.md"),
        ] {
            assert_str_eq!(reads(GRAPH, &events, "check", lap), expected);
        }
    }
}
