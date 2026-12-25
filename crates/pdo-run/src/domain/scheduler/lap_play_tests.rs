//! A Run of a bounded loop played in memory, for the tests of the lap in
//! progress: complete a node, read what started.

use super::convergence_tests::node;
use super::*;
use crate::domain::state::{LoopState, NodeStatus, RunState};

type Fields = HashMap<String, HashMap<String, serde_yaml::Value>>;

/// A Run played in memory the way `complete_node` drives one: the routing of
/// the completed node, what it released, the pruning, the readiness sweep, then
/// the end.
pub(super) struct Play {
    pub pipeline: PipelineDef,
    pub run: RunState,
    pub fields: Fields,
    /// What the last completion did: `b2` (node `b` starts lap 2), `END`,
    /// `PARK:<code>`.
    pub log: Vec<String>,
    pub vars: HashMap<String, serde_yaml::Value>,
}

/// The loop `members` (its entry first) over `edges`, each `(from, to, when)`:
/// the edge fires when the verdict of `from` is `when` (`""`: always). The
/// nodes of `on_demand` run on the user's demand only.
pub(super) fn play(
    edges: &[(&str, &str, &str)],
    members: &[&str],
    max_iter: i64,
    on_demand: &[&str],
) -> Play {
    let mut ids: Vec<&str> = Vec::new();
    for id in edges.iter().flat_map(|(from, to, _)| [*from, *to]) {
        if !ids.contains(&id) && id != "start" && id != "end" {
            ids.push(id);
        }
    }
    let mut yaml = String::from(
        "name: laps\nnodes:\n  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }\n  - { id: end, name: End, type: end, inputs: [{ name: result }] }\n",
    );
    for id in ids {
        let on_demand = on_demand.contains(&id);
        yaml += &format!("  - {{ id: {id}, name: {id}, type: agent, on_demand: {on_demand}, outputs: [{{ name: out }}] }}\n");
    }
    yaml += "edges:\n";
    for (from, to, when) in edges {
        let port = if *from == "start" {
            "user_prompt"
        } else {
            "out"
        };
        let into = if *to == "end" { "result" } else { "in" };
        yaml += &format!(
            "  - source: {{ node: {from}, port: {port} }}\n    target: {{ node: {to}, port: {into} }}\n"
        );
        if !when.is_empty() {
            yaml += &format!("    when: {{ verdict: {{ eq: {when} }} }}\n");
        }
    }
    yaml += &format!(
        "loops:\n  - {{ id: l, kind: bounded, members: [{}], max_iter: {max_iter} }}\n",
        members.join(", ")
    );
    let mut play = Play {
        pipeline: pdo_pipeline::domain::pipeline::parse_pipeline(&yaml)
            .unwrap()
            .pipeline,
        run: RunState::new("run-1".into(), "laps".into()),
        fields: HashMap::new(),
        log: Vec::new(),
        vars: HashMap::new(),
    };
    play.run.status = crate::domain::state::RunStatus::Running;
    play.run.loop_states.insert(
        "l".into(),
        LoopState {
            loop_node_id: "l".into(),
            current_iter: 1,
            max_iter,
            break_received: false,
            done: false,
        },
    );
    play.sweep();
    play
}

impl Play {
    pub fn at_work(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .run
            .nodes
            .values()
            .filter(|n| !n.status.is_settled_complete())
            .map(|n| n.node_id.clone())
            .collect();
        ids.sort();
        ids
    }

    fn laps(&self, id: &str) -> Vec<(i64, NodeStatus)> {
        self.run.nodes.get(id).map_or_else(Vec::new, |n| {
            n.iterations
                .iter()
                .map(|lap| (lap.iter, lap.status.clone()))
                .collect()
        })
    }

    /// Start `id` at `iter`, unless the launch guard refuses it: the node is at
    /// work, or settled that lap already.
    pub fn start(&mut self, id: &str, iter: i64) {
        let mut laps = self.laps(id);
        if laps
            .iter()
            .any(|(lap, status)| *lap == iter || !status.is_settled_complete())
        {
            return;
        }
        laps.push((iter, NodeStatus::Running));
        self.run.nodes.insert(id.into(), node(id, &laps));
        self.log.push(format!("{id}{iter}"));
    }

    fn apply(&mut self, actions: Vec<SchedulerAction>) {
        for action in actions {
            match action {
                SchedulerAction::Spawn { node_id, iter } => self.start(&node_id, iter),
                SchedulerAction::LoopIterStarted { iter, .. } => {
                    self.run.loop_states.get_mut("l").unwrap().current_iter = iter;
                }
                SchedulerAction::Complete => self.log.push("END".into()),
                SchedulerAction::Interrupt { reason_code, .. } => {
                    self.log.push(format!("PARK:{reason_code}"));
                }
                other => panic!("unexpected {other:?}"),
            }
        }
    }

    pub fn over(&self) -> bool {
        self.log.iter().any(|l| l == "END" || l.starts_with("PARK"))
    }

    fn prune(&mut self) {
        loop {
            let dead = unreachable_nodes(&self.pipeline, &self.run, &self.fields, &self.vars);
            if dead.is_empty() || self.over() {
                return;
            }
            let ids: Vec<String> = dead.into_iter().map(|(id, _)| id).collect();
            for id in &ids {
                let mut skipped = node(id, &[(1, NodeStatus::Skipped)]);
                skipped.pruned = true;
                self.run.nodes.insert(id.clone(), skipped);
            }
            let released =
                released_by_pruning(&self.pipeline, &self.run, &ids, &self.fields, &self.vars);
            self.apply(released);
        }
    }

    pub fn sweep(&mut self) {
        let ready = dispatcher::compute_ready_to_spawn(&self.pipeline, &self.run);
        let ready = dispatcher::hold_pending_loop_exits(
            &self.pipeline,
            &self.run,
            ready,
            &self.fields,
            &self.vars,
        );
        for r in ready {
            self.start(&r.node_id, r.iter);
        }
    }

    /// `id` ends the lap it works on, with `verdict`.
    pub fn settle(&mut self, id: &str, verdict: &str) {
        let mut laps = self.laps(id);
        let lap = laps.last_mut().unwrap_or_else(|| panic!("{id} never ran"));
        assert_eq!(lap.1, NodeStatus::Running, "{id} is not at work");
        lap.1 = NodeStatus::Completed;
        self.run.nodes.insert(id.into(), node(id, &laps));
        let verdict = serde_yaml::Value::String(verdict.into());
        self.fields
            .insert(id.into(), HashMap::from([("verdict".into(), verdict)]));
    }

    /// `id` ends with `verdict`: what that started, in order.
    pub fn done(&mut self, id: &str, verdict: &str) -> Vec<String> {
        self.log.clear();
        self.settle(id, verdict);
        let routed = evaluate_outgoing_edges_full(
            &self.pipeline,
            &self.run,
            id,
            &self.vars,
            &self.fields[id],
            &self.fields,
        );
        self.apply(routed);
        if !self.over() {
            let released = released_in_lap(&self.pipeline, &self.run, id, &self.fields, &self.vars);
            self.apply(released);
        }
        if !self.over() {
            if let Some(end) =
                end_reached_action(&self.pipeline, &self.run, &self.fields, &self.vars)
            {
                self.apply(vec![end]);
            }
        }
        if !self.over() {
            self.prune();
        }
        if !self.over() {
            self.sweep();
        }
        self.log.clone()
    }

    /// Ends `ids` in turn with a verdict no edge reads.
    pub fn all_done(&mut self, ids: &[&str]) {
        for id in ids {
            self.done(id, "x");
        }
    }
}

pub(super) const NOTHING: [&str; 0] = [];

/// `b` runs between `a` and the join `c`, which `a` feeds too.
pub(super) const TRIANGLE: [(&str, &str, &str); 6] = [
    ("start", "a", ""),
    ("a", "b", ""),
    ("b", "c", ""),
    ("a", "c", ""),
    ("c", "a", "FAIL"),
    ("c", "end", "PASS"),
];
