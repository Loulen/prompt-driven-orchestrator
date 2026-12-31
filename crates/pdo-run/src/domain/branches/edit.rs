//! Was what decided an edge rewritten since? Nothing in the log says that a Run's
//! pipeline was saved: the Run keeps the rules it was launched with, and its
//! pipeline file the date it was last written.

use std::collections::BTreeMap;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::laps::Question;
use super::*;
use crate::domain::loop_region::bounded_region_reentered_by_edge;
use pdo_pipeline::domain::pipeline::{limited_loop, LoopKind};

/// Where a `RunStarted` keeps the [`Rules`] of its Run.
pub const RULES_KEY: &str = "routing_rules";

/// What the routing of a pipeline reads, as it was written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rules {
    /// In the order of the pipeline.
    edges: Vec<EdgeRule>,
    /// The laps allowed to each bounded loop, by id.
    laps: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct EdgeRule {
    source_node: String,
    source_ports: Vec<String>,
    target_node: String,
    target_port: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    when: Option<Value>,
    #[serde(default, rename = "else")]
    is_else: bool,
    #[serde(default)]
    limit: bool,
}

fn json(written: &serde_yaml::Value) -> Value {
    serde_json::to_value(written).unwrap_or_else(|_| format!("{written:?}").into())
}

impl Rules {
    pub fn of(pipeline: &PipelineDef) -> Self {
        let edge = |e: &EdgeDef| EdgeRule {
            source_node: e.source.node.clone(),
            source_ports: e.source.ports.clone(),
            target_node: e.target.node.clone(),
            target_port: e.target.port.clone(),
            when: e.when.as_ref().map(json),
            is_else: e.is_else,
            limit: e.limit,
        };
        let loops = pipeline.loops.iter();
        let bounded = loops.filter(|region| region.kind == LoopKind::Bounded);
        let laps = |r: &LoopRegion| (r.id.clone(), r.max_iter.as_ref().map_or(Value::Null, json));
        Self {
            edges: pipeline.edges.iter().map(edge).collect(),
            laps: bounded.map(laps).collect(),
        }
    }
}

/// The last time the pipeline of a Run was written.
pub struct LastEdit {
    /// The number of events the log had then.
    position: usize,
    /// `None`: the Run was launched before its rules were kept.
    launched: Option<Rules>,
    now: Rules,
}

/// The date of a file is that of the last tick of the kernel's clock.
const CLOCK_TICK: Duration = Duration::from_millis(10);

impl LastEdit {
    /// `written_at`: the date of the pipeline file. `None` when nothing dates an edit.
    pub fn of(
        pipeline: &PipelineDef,
        events: &[Event],
        run_state: &RunState,
        written_at: Option<SystemTime>,
    ) -> Option<Self> {
        let payload = |e: &Event, key: &str| e.payload.as_ref().and_then(|p| p.get(key)).cloned();
        let started = events.iter().find(|e| e.kind == EventKind::RunStarted);
        let launched = started.and_then(|e| payload(e, RULES_KEY));
        let launched: Option<Rules> = launched.and_then(|r| serde_json::from_value(r).ok());
        // Before the rules were kept, archiving a Run dated its pipeline anew.
        let is_dated = launched.is_some() || run_state.status != RunStatus::Archived;
        let by_date = written_at.filter(|_| is_dated).and_then(|at| {
            let is_before = |e: &Event| {
                let ts = pdo_kernel::clock::parse_iso(&e.ts);
                ts.is_some_and(|ts| ts <= at + CLOCK_TICK)
            };
            events.iter().rposition(is_before)
        });
        let by_log = events.iter().rposition(|e| {
            e.kind == EventKind::PipelineModified && payload(e, "kind") != Some("prompt".into())
        });
        Some(Self {
            position: by_date.max(by_log)? + 1,
            launched,
            now: Rules::of(pipeline),
        })
    }
}

impl<O: Outputs> Reader<'_, O> {
    /// Was what decided `edge` at that lap written after its source ended it? Not
    /// told apart when the pipeline was saved twice since: the last save counts.
    pub(super) fn is_rewritten(
        &self,
        question: &Question,
        edge: &EdgeDef,
        judged: &Judged<'_>,
        then: &RunState,
    ) -> bool {
        let edit = self.edit.as_ref();
        let Some(edit) = edit.filter(|edit| question.settled <= edit.position) else {
            return false;
        };
        // Its source never ended: whatever was written, it was not taken.
        let is_taken = matches!(judged.taken, Taken::Yes { .. });
        if judged.read.is_none() && !is_taken && !edge.limit {
            return false;
        }
        let Some(launched) = &edit.launched else {
            return self.is_new(edge) || edge.when.is_some() || edge.is_else || edge.limit;
        };
        let rule = &edit.now.edges[question.edge];
        if !launched.edges.contains(rule) {
            return true;
        }
        let region = limited_loop(self.pipeline, edge);
        // The other edges it was decided on: its sisters for an `else`, those of the
        // loop for a « limit reached ».
        let decides = |other: &EdgeRule| match region {
            Some(region) => [&other.source_node, &other.target_node]
                .iter()
                .all(|end| region.members.contains(end)),
            None => {
                let shares_a_port = |port| rule.source_ports.contains(port);
                rule.is_else
                    && other.when.is_some()
                    && other.source_node == rule.source_node
                    && other.source_ports.iter().any(shares_a_port)
            }
        };
        let gone = |from: &Rules, to: &Rules| {
            let mut deciding = from.edges.iter().filter(|other| decides(other));
            deciding.any(|other| !to.edges.contains(other))
        };
        if gone(launched, &edit.now) || gone(&edit.now, launched) {
            return true;
        }
        let (source, target) = (&edge.source.node, &edge.target.node);
        let back = || bounded_region_reentered_by_edge(self.pipeline, source, target);
        // An edge back that opened the next lap was taken, however many are allowed.
        let bound = region.or_else(|| back().filter(|_| question.is_last));
        bound.is_some_and(|region| edit.moved_the_end(region, question.lap, then))
    }
}

impl LastEdit {
    /// May `lap` be the last one of `region` under one of its two numbers of laps, and
    /// not under the other? A number of laps in the log wins over the file.
    fn moved_the_end(&self, region: &LoopRegion, lap: Option<i64>, then: &RunState) -> bool {
        let launched = self.launched.as_ref().and_then(|r| r.laps.get(&region.id));
        let now = self.now.laps.get(&region.id);
        if launched == now || then.region_max_iter_overrides.contains_key(&region.id) {
            return false;
        }
        let count = |laps: Option<&Value>| laps.and_then(Value::as_i64).unwrap_or(0);
        lap.is_none_or(|lap| lap >= count(launched).min(count(now)))
    }
}
