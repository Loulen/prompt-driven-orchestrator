//! Which laps an edge is asked about, and where each of them ends in the Run's log:
//! the state the Run had there is the one its routing decided on.

use std::collections::HashMap;

use crate::domain::event::{Event, EventKind};
use crate::domain::loop_region::bounded_region_for_member;
use crate::domain::state::RunState;
use pdo_pipeline::domain::pipeline::{limited_loop, LoopKind, LoopRegion, PipelineDef};

/// One edge at one lap. The positions are numbers of events from the start of the
/// log.
pub(super) struct Question {
    pub edge: usize,
    /// `None`: the source of the edge is in no bounded loop.
    pub lap: Option<i64>,
    pub is_last: bool,
    /// Just after the source ended that lap.
    pub settled: usize,
    /// Where the lap ends: before anything opens the next one.
    pub cut: usize,
    /// Just before each command sent in between that changes how the Run is routed.
    pub before_commands: Vec<usize>,
}

/// The commands that change what the routing decides for a node that already ended.
const ROUTING_COMMANDS: [&str; 4] = [
    "force_route",
    "set_region_max_iter",
    "bump_region",
    "end_region",
];

/// What the log says of each node and of each bounded loop, by position.
struct Log<'a> {
    length: usize,
    nodes: HashMap<&'a str, Vec<(usize, i64, &'a EventKind)>>,
    /// Each time a lap of the loop is opened, or one of its members started in it.
    openings: HashMap<&'a str, Vec<(usize, i64)>>,
    commands: Vec<usize>,
}

/// The end of a lap for one node.
struct End {
    settled: usize,
    cut: usize,
}

impl<'a> Log<'a> {
    fn read(pipeline: &'a PipelineDef, events: &'a [Event]) -> Self {
        let mut log = Self {
            length: events.len(),
            nodes: HashMap::new(),
            openings: HashMap::new(),
            commands: Vec::new(),
        };
        for (at, event) in events.iter().enumerate() {
            let payload = |key: &str| event.payload.as_ref().and_then(|p| p.get(key));
            match &event.kind {
                EventKind::LoopIterStarted => {
                    let id = payload("loop_node_id").and_then(|v| v.as_str());
                    let lap = payload("iter").and_then(|v| v.as_i64()).unwrap_or(1);
                    if let Some(id) = id {
                        log.openings.entry(id).or_default().push((at, lap));
                    }
                }
                EventKind::CommandIssued => {
                    let kind = payload("command").and_then(|v| v.as_str());
                    if kind.is_some_and(|kind| ROUTING_COMMANDS.contains(&kind)) {
                        log.commands.push(at);
                    }
                }
                kind if is_step(kind) => {
                    let Some(id) = event.node_id.as_deref() else {
                        continue;
                    };
                    let lap = event.iter.unwrap_or(1);
                    log.nodes.entry(id).or_default().push((at, lap, kind));
                    let region = bounded_region_for_member(pipeline, id);
                    if let Some(region) = region.filter(|_| is_start(kind)) {
                        let openings = log.openings.entry(&region.id).or_default();
                        openings.push((at, lap));
                    }
                }
                _ => {}
            }
        }
        log
    }

    fn openings(&self, region: &LoopRegion) -> &[(usize, i64)] {
        self.openings.get(region.id.as_str()).map_or(&[], |o| o)
    }

    /// The last lap `region` played, or is about to.
    fn last_lap(&self, region: &LoopRegion, run_state: &RunState) -> i64 {
        let members = region.members.iter();
        let played = members.filter_map(|m| run_state.nodes.get(m).map(|n| n.iter));
        let played = played.max().unwrap_or(1).max(1);
        let counter = run_state.loop_states.get(region.id.as_str());
        let opened = counter.map_or(1, |ls| ls.current_iter);
        // Opened before a Retry played the lap before it again: it is taken back.
        let is_next = opened > played && {
            let last = self.openings(region).last();
            last.is_some_and(|(_, lap)| *lap == opened)
        };
        match is_next && run_state.status.is_live() {
            true => opened,
            false => played,
        }
    }

    /// Where `lap` of `region` ends: the last time it was played, for a Retry may
    /// play it again.
    fn end_of_lap(&self, region: &LoopRegion, lap: i64) -> End {
        let openings = self.openings(region);
        let last = openings.iter().rposition(|(_, opened)| *opened == lap);
        let after = &openings[last.map_or(0, |i| i + 1)..];
        let next = after.iter().find(|(_, opened)| *opened > lap);
        End {
            settled: last.map_or(0, |i| openings[i].0 + 1),
            cut: next.map_or(self.length, |(at, _)| *at),
        }
    }

    /// Where `node` ended `lap`: later than its loop, which may have moved on while
    /// it was at work.
    fn end_of(&self, node: &str, region: Option<(&LoopRegion, i64)>) -> End {
        let steps = self.nodes.get(node).map_or(&[][..], |steps| steps);
        let Some((region, lap)) = region else {
            let done = steps.iter().rfind(|(.., kind)| is_end(kind));
            return End {
                settled: done.map_or(0, |(at, ..)| at + 1),
                cut: self.length,
            };
        };
        let loop_end = self.end_of_lap(region, lap);
        let started = steps
            .iter()
            .rposition(|(_, at_lap, kind)| *at_lap == lap && is_start(kind));
        let played = &steps[started.unwrap_or(0)..];
        let moved_on =
            |(_, at_lap, kind): &&(usize, i64, &EventKind)| *at_lap > lap && is_start(kind);
        let until = played.iter().find(moved_on).map_or(self.length, |s| s.0);
        let mut own = played
            .iter()
            .filter(|(at, at_lap, _)| *at < until && *at_lap == lap);
        let last = own.clone().next_back().map_or(0, |(at, ..)| at + 1);
        let done = own.rfind(|(.., kind)| is_end(kind));
        End {
            settled: done.map_or(loop_end.settled, |(at, ..)| at + 1),
            cut: loop_end.cut.max(last),
        }
    }
}

fn is_start(kind: &EventKind) -> bool {
    matches!(kind, EventKind::NodeStarted | EventKind::NodeWaiting)
}

fn is_end(kind: &EventKind) -> bool {
    matches!(
        kind,
        EventKind::NodeCompleted | EventKind::NodeAutoCompleted
    )
}

fn is_step(kind: &EventKind) -> bool {
    let is_cut = matches!(
        kind,
        EventKind::NodeFailed | EventKind::NodeStopped | EventKind::NodeInterrupted
    );
    is_start(kind) || is_end(kind) || is_cut
}

/// Every edge of the Run at every lap it had, the latest first.
pub(super) fn questions(
    pipeline: &PipelineDef,
    events: &[Event],
    run_state: &RunState,
) -> Vec<Question> {
    let log = Log::read(pipeline, events);
    let mut questions = Vec::new();
    for (index, edge) in pipeline.edges.iter().enumerate() {
        let source = edge.source.node.as_str();
        let region = limited_loop(pipeline, edge)
            .or_else(|| bounded_region_for_member(pipeline, source))
            .filter(|region| region.kind == LoopKind::Bounded);
        let last_lap = region.map_or(1, |region| log.last_lap(region, run_state));
        for lap in (1..=last_lap).rev() {
            let is_last = lap == last_lap;
            let lap_of = region.map(|region| (region, lap));
            // A « limit reached » edge speaks for every member of its loop.
            let end = match region.filter(|_| edge.limit) {
                Some(region) => {
                    let ends = region.members.iter().map(|m| log.end_of(m, lap_of));
                    let last = ends.reduce(|a, b| End {
                        settled: a.settled.max(b.settled),
                        cut: a.cut.max(b.cut),
                    });
                    last.unwrap_or_else(|| log.end_of(source, lap_of))
                }
                None => log.end_of(source, lap_of),
            };
            let cut = if is_last { log.length } else { end.cut };
            let commands = log.commands.iter().copied();
            questions.push(Question {
                edge: index,
                lap: region.map(|_| lap),
                is_last,
                settled: end.settled,
                cut,
                before_commands: commands
                    .filter(|at| (end.settled..cut).contains(at))
                    .collect(),
            });
        }
    }
    questions
}
