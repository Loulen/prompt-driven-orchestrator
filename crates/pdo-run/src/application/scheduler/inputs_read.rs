//! What a node about to start reads of the nodes before it: at which lap, and which
//! of them delivered nothing. A « limit reached » edge brings it the output of the
//! member that asked for one more lap, whichever member the edge is drawn from.

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::Path;

use super::frontmatter::{incoming_frontmatter, resolve_source_frontmatter};
use crate::domain::input_resolution::{
    absent_sources, last_completed_laps_as_of, resolved_repeated_iters, resolved_source_iters,
    Absence, Routing,
};
use crate::domain::scheduler::{limited_loops_into, read_past_the_limit};
use crate::domain::state::RunState;
use pdo_pipeline::domain::pipeline::PipelineDef;

/// The inputs of a node, resolved for its start.
pub struct InputsRead<'a> {
    /// The pipeline whose edges they come by ([`pipeline_as_read`]).
    pub pipeline: Cow<'a, PipelineDef>,
    pub source_iters: HashMap<String, i64>,
    pub repeated_iters: HashMap<String, Vec<i64>>,
    /// A source counts as delivered only if its edge into the node fired at the lap
    /// read (ADR-0082, CORE-651).
    pub absent_sources: HashMap<String, Absence>,
}

impl<'a> InputsRead<'a> {
    /// Of a Run whose state cannot be read.
    pub fn nothing(pipeline: &'a PipelineDef) -> Self {
        Self {
            pipeline: Cow::Borrowed(pipeline),
            source_iters: HashMap::new(),
            repeated_iters: HashMap::new(),
            absent_sources: HashMap::new(),
        }
    }
}

/// The inputs `node_id` reads when it starts `iter`, on the state of the Run now.
pub fn inputs_read<'a>(
    pipeline: &'a PipelineDef,
    run_state: &RunState,
    node_id: &str,
    iter: i64,
    artifacts_dir: &Path,
    vars: &HashMap<String, serde_yaml::Value>,
) -> InputsRead<'a> {
    let pipeline = pipeline_as_read(pipeline, run_state, node_id, iter, artifacts_dir, vars);
    let source_iters = resolved_source_iters(&pipeline, run_state, node_id, iter);
    let routing = Routing {
        source_iters: &source_iters,
        frontmatter_by_node: &incoming_frontmatter(&pipeline, &source_iters, artifacts_dir),
        vars,
    };
    let absent_sources = absent_sources(&pipeline, run_state, node_id, iter, &routing);
    InputsRead {
        repeated_iters: resolved_repeated_iters(&pipeline, run_state, node_id),
        absent_sources,
        source_iters,
        pipeline,
    }
}

/// `pipeline` with the « limit reached » edges into `node_id` drawn from the member
/// whose output they bring, at the time `node_id` ran `iter`, or now.
pub fn pipeline_as_read<'a>(
    pipeline: &'a PipelineDef,
    run_state: &RunState,
    node_id: &str,
    iter: i64,
    artifacts_dir: &Path,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Cow<'a, PipelineDef> {
    let loops = limited_loops_into(pipeline, node_id).into_iter();
    let members: Vec<&str> = loops
        .flat_map(|region| region.members.iter().map(String::as_str))
        .collect();
    if members.is_empty() {
        return Cow::Borrowed(pipeline);
    }
    let laps = last_completed_laps_as_of(run_state, &members, node_id, iter);
    let fields = laps
        .iter()
        .map(|(id, lap)| {
            let fields = resolve_source_frontmatter(pipeline, id, *lap, artifacts_dir);
            (id.clone(), fields)
        })
        .collect();
    read_past_the_limit(pipeline, run_state, node_id, &laps, &fields, vars)
}
