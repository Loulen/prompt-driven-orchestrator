//! The branches a Run took (ADR draft-branches-prises-a-la-lecture): for each edge,
//! lap by lap, whether it was taken and the value its condition read. Worked out
//! when it is read, with the routing function of the scheduler, from the log and
//! the artifacts: nothing is written for it, so a Run of the past has its answer.

mod edit;
mod laps;
mod reading;

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;
use ts_rs::TS;

use crate::domain::event::{Event, EventKind};
use crate::domain::projection::project_along;
use crate::domain::scheduler::{
    awaited_by_a_branch, branch_taken, AskedLap, HeldBack, Judged, Taken,
};
use crate::domain::state::{RunState, RunStatus};
pub use edit::{LastEdit, Rules, RULES_KEY};
use laps::{questions, Question};
use pdo_pipeline::domain::pipeline::{EdgeDef, LoopRegion, PipelineDef};

/// The frontmatter fields of one node.
pub type Fields = HashMap<String, serde_yaml::Value>;

/// The branches of a Run, one entry per edge of its pipeline, in its order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct RunBranches {
    pub edges: Vec<EdgeBranches>,
}

/// One edge. Its two ends say which one it is to a reader whose pipeline changed
/// since.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct EdgeBranches {
    pub source_node: String,
    pub source_ports: Vec<String>,
    pub target_node: String,
    pub target_port: String,
    /// Latest first. One entry, without a number, when no loop plays the edge again.
    pub laps: Vec<LapBranch>,
    /// The nodes its target waits for, now that the edge is taken.
    pub waits_for: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct LapBranch {
    pub lap: Option<i64>,
    pub outcome: BranchOutcome,
    /// Taken by a route forced by hand, whatever its condition says.
    pub forced: bool,
    pub read: Vec<ReadValue>,
    pub reason: Option<BranchReason>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum BranchOutcome {
    Taken,
    NotTaken,
    /// Its source has yet to end.
    Pending,
    /// What it was decided on is gone.
    Unknown,
}

/// Why an edge that fired was not taken, or why it can no longer be judged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum BranchReason {
    NoLapLeft,
    LoopClosed,
    CostCap,
    MissingOutput,
    PipelineChanged,
}

/// A field a condition reads, and its value. `None`: the output does not have it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ReadValue {
    pub field: String,
    pub value: Option<String>,
}

/// What the nodes of the Run wrote, read by the caller.
pub trait Outputs {
    /// What every settled node of `run_state` wrote, as the scheduler reads it.
    fn completed(&mut self, run_state: &RunState) -> HashMap<String, Fields>;
    /// The outputs `node_id` declares and whose file is gone, at `lap`.
    fn missing(&mut self, node_id: &str, lap: i64) -> Vec<String>;
}

/// Everything the branches of a Run are read from.
pub struct Reader<'a, O> {
    pub pipeline: &'a PipelineDef,
    pub events: &'a [Event],
    /// The state of the Run now.
    pub run_state: &'a RunState,
    pub vars: &'a Fields,
    pub edit: Option<LastEdit>,
    pub outputs: &'a mut O,
}

impl<O: Outputs> Reader<'_, O> {
    pub fn read(mut self) -> RunBranches {
        let questions = questions(self.pipeline, self.events, self.run_state);
        let mut at: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (id, question) in questions.iter().enumerate() {
            for position in question.before_commands.iter().chain([&question.cut]) {
                at.entry(*position).or_default().push(id);
            }
        }
        let mut answers: Vec<Option<LapBranch>> = vec![None; questions.len()];
        let mut waits: HashMap<usize, Vec<String>> = HashMap::new();
        let events = self.events;
        project_along(events, at.keys().copied(), |position, then| {
            let fields = self.outputs.completed(then);
            for id in &at[&position] {
                let question = &questions[*id];
                let edge = &self.pipeline.edges[question.edge];
                let answer = self.judge(question, then, &fields);
                if position < question.cut {
                    // Only what the Run did before the command: the command changes
                    // the rest.
                    let done = answer.outcome == BranchOutcome::Taken
                        && self.has_led_to(edge, question.settled, position);
                    answers[*id] = answers[*id].take().or(done.then_some(answer));
                    continue;
                }
                if question.is_last
                    && answer.outcome == BranchOutcome::Taken
                    && then.status.is_live()
                {
                    let (pipeline, vars) = (self.pipeline, self.vars);
                    let awaited = awaited_by_a_branch(pipeline, then, edge, &fields, vars);
                    waits.insert(question.edge, awaited);
                }
                let undone = answer.outcome == BranchOutcome::NotTaken;
                let earlier = answers[*id].take().filter(|_| undone);
                answers[*id] = Some(earlier.unwrap_or(answer));
            }
        });
        let edge = |e: &EdgeDef| EdgeBranches {
            source_node: e.source.node.clone(),
            source_ports: e.source.ports.clone(),
            target_node: e.target.node.clone(),
            target_port: e.target.port.clone(),
            laps: Vec::new(),
            waits_for: Vec::new(),
        };
        let mut edges: Vec<EdgeBranches> = self.pipeline.edges.iter().map(edge).collect();
        for (question, answer) in questions.iter().zip(answers) {
            edges[question.edge].laps.extend(answer);
        }
        for (index, awaited) in waits {
            edges[index].waits_for = awaited;
        }
        RunBranches { edges }
    }

    /// `then`: the state of the Run when the lap ended, or before a command.
    fn judge(
        &mut self,
        question: &Question,
        then: &RunState,
        fields: &HashMap<String, Fields>,
    ) -> LapBranch {
        let (pipeline, now) = (self.pipeline, self.run_state);
        let edge = &pipeline.edges[question.edge];
        let source = now.nodes.get(&edge.source.node);
        let at_work = source.is_some_and(|n| {
            !n.status.is_settled_complete() && question.lap.is_none_or(|lap| n.iter == lap)
        });
        let asked = AskedLap {
            lap: question.lap,
            is_last: question.is_last,
            is_open: now.status.is_live() && (question.is_last || at_work),
        };
        let judged = branch_taken(pipeline, then, edge, asked, fields, self.vars);
        let (outcome, forced, reason) = match judged.taken {
            Taken::Yes { forced } => (BranchOutcome::Taken, forced, None),
            Taken::No(why) => (BranchOutcome::NotTaken, false, why.map(BranchReason::from)),
            Taken::NotYet => (BranchOutcome::Pending, false, None),
            Taken::Unknown => (BranchOutcome::Unknown, false, None),
        };
        let mut answer = LapBranch {
            lap: question.lap,
            outcome,
            forced,
            read: self.values_read(edge, &judged, then, fields),
            reason,
        };
        if let Some(lost) = self.lost(question, edge, &judged, then, fields) {
            answer.outcome = BranchOutcome::Unknown;
            answer.reason = Some(lost);
            // What a condition written since reads says nothing of that lap.
            let is_read = lost != BranchReason::PipelineChanged;
            answer.read.retain(|read| is_read && read.value.is_some());
        }
        answer
    }

    /// Did what `edge` leads to start between two positions of the log?
    fn has_led_to(&self, edge: &EdgeDef, from: usize, to: usize) -> bool {
        let target = edge.target.node.as_str();
        let started = |e: &Event| match e.kind {
            EventKind::NodeStarted | EventKind::NodeWaiting => e.node_id.as_deref() == Some(target),
            EventKind::RunCompleted | EventKind::RunHalted => {
                use pdo_pipeline::domain::pipeline::NodeType;
                let mut nodes = self.pipeline.nodes.iter();
                nodes.any(|n| n.id == target && n.node_type == NodeType::End)
            }
            _ => false,
        };
        self.events[from..to].iter().any(started)
    }
}

impl From<HeldBack> for BranchReason {
    fn from(why: HeldBack) -> Self {
        match why {
            HeldBack::NoLapLeft => Self::NoLapLeft,
            HeldBack::LoopClosed => Self::LoopClosed,
            HeldBack::CostCap => Self::CostCap,
        }
    }
}
