//! Plays a Run of a pipeline in memory and tells what the scheduler decides after each gesture.
//!
//! The pipeline is written as in `src/domain/graph_text.rs`. The play is one gesture per `> ` line,
//! then the events it added to the Run's log. A node that starts is followed by what it reads,
//! `in: gen#1/out` for the port `out` of the first lap of `gen`. A node thrown away by a Retry goes
//! whole, `work from lap 2` keeps its laps before, `work#2` its other items.
//!
//! The gestures:
//!
//! - `> launch` starts the entry nodes, `> tick` is any later pass of the scheduler;
//! - `> check {"verdict": "FAIL"}` completes the running lap of a node with these fields in its
//!   outputs, `> worker#2` one lap among several, and `> check answers {…}` stops before anything is
//!   routed from that answer;
//! - `> {"kind": "end_region", …}` is a command of the operator, `> retry build` the button of a
//!   node (`start`, `stop`, `retry` and its `preview`) or what its agent says (`done`, `release`,
//!   `fail` and `skip` with a reason): each is followed by what it answers. `> retry work {"iter": 2}`
//!   names an item of a collection;
//! - `> node_failed build#1 {…}`, `> run_failed` and `> loop_iter_started {…}` are events that came from
//!   elsewhere;
//! - `> boss launches c1` starts a child Run from a node, `> child c1 run_failed` is an event of that
//!   Run, `> forget c1` erases it;
//! - `> cost fix 4.5` is what the loop has cost so far, `> cost fix 4.5 partial`, `> cost fix unknown`;
//! - `> cap 1` is how many sessions the instance runs at once;
//! - what happens on the machine is told by `machine.rs`.
//!
//! A line that ends with `?` is compared up to there only. PDO answers something at that place that its
//! documents do not say, or say otherwise: the comment above the play tells which.

use std::cell::Cell;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::response::Response;
use pdo_kernel::Actor;
use pdo_run::application::commands::RunCommandRequest;
use pdo_run::application::complete_node::CompleteNode;
use pdo_run::application::events::append_event;
use pdo_run::application::fail_node::FailNode;
use pdo_run::application::ports::InstanceDefaults;
use pdo_run::application::release_completion::ReleaseCompletion;
use pdo_run::application::retry_node::RetryNode;
use pdo_run::application::retry_preview::retry_preview;
use pdo_run::application::scheduler::advance::advance_run;
use pdo_run::application::skip_node::SkipNode;
use pdo_run::application::start_node::StartNode;
use pdo_run::application::stop_node::StopNode;
use pdo_run::domain::event::EventKind;
use pdo_run::domain::projection::project;
use pdo_run::domain::state::{LoopCost, NodeStatus};
use serde_json::{json, Value};

use crate::fakes::*;
use crate::graph_text::pipeline;

const BUTTONS: [&str; 8] = [
    "retry", "stop", "start", "preview", "done", "release", "fail", "skip",
];

/// One Run being played.
pub struct Play {
    pub w: World,
    /// Who makes the gestures.
    pub actor: Actor,
    /// The tasks alive when nothing is going on.
    at_rest: Cell<usize>,
    pub transcripts: Mutex<Vec<PathBuf>>,
}

fn tasks() -> usize {
    tokio::runtime::Handle::current()
        .metrics()
        .num_alive_tasks()
}

impl Play {
    /// The Run `r1` of the pipeline `graph`, before anything is launched.
    pub async fn on(graph: &str) -> Play {
        let w = world();
        seed_frozen(&w, "r1", &pipeline(graph).to_string()).await;
        Play::of(w)
    }

    pub fn of(w: World) -> Play {
        let at_rest = Cell::new(tasks());
        Play {
            at_rest,
            actor: Actor::LocalOperator,
            w,
            transcripts: Mutex::default(),
        }
    }

    /// Waits for what the gesture left running. The clock of the test is paused: a delay is over as
    /// soon as nothing else runs.
    async fn finished(&self) {
        let start = Instant::now();
        loop {
            // The paused clock does not move while a blocking task runs: this waits for them too.
            tokio::time::sleep(Duration::from_millis(1)).await;
            if tasks() <= self.at_rest.get() {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "still running");
        }
    }

    /// Leaves a node that waits for its child Runs the time to look at them: every 5 seconds at most.
    pub async fn children_looked_at(&self) {
        tokio::time::sleep(Duration::from_secs(6)).await;
        self.at_rest.set(tasks());
    }

    async fn event(&self, run: &str, kind: &str, node: Option<(&str, i64)>, fields: Value) {
        let kind = serde_json::from_value(json!(kind)).unwrap();
        let mut event = event(run, kind, node.map(|(node, _)| node));
        event.iter = node.map(|(_, iter)| iter);
        event.payload = Some(fields).filter(|fields| !fields.is_null());
        append_event(&self.w.runs, &event).await.unwrap();
    }

    /// What was answered to a gesture of the operator, after what the gesture left running.
    pub async fn gesture(&self, told: &str) -> String {
        let (name, fields) = told.split_at(told.find('{').unwrap_or(told.len()));
        let fields: Value = match fields {
            "" => Value::Null,
            fields => serde_json::from_str(fields).unwrap_or_else(|e| panic!("{told}: {e}")),
        };
        let words: Vec<_> = name.split_whitespace().collect();
        let mut answer = None;
        if let Some(told) = self.on_the_machine(&words).await {
            self.finished().await;
            return told;
        }
        match (words.as_slice(), &fields) {
            (["launch" | "tick"], _) => drop(advance_run(&self.w.runs, "r1").await),
            ([], command) => answer = Some(self.command(command.clone()).await),
            ([button, node], fields) if BUTTONS.contains(button) => {
                answer = Some(self.button(button, node, fields).await)
            }
            (["cap", cap], _) => self.defaults(|d| d.session_cap = Some(cap.parse().unwrap())),
            // The Runs of a parent cannot be asked for: all of them are read.
            (["no", "index"], _) => *self.w.store.unindexed.lock().unwrap() = true,
            (["cost", region, usd], _) => self.cost(region, usd, ""),
            (["cost", region, usd, known], _) => self.cost(region, usd, known),
            ([node, "launches", child], _) => {
                let parent = json!({"parent_run_id": "r1", "parent_node_id": node});
                self.event(child, "run_started", None, parent).await;
            }
            (["child", child, kind], _) => {
                self.event(child, kind, None, fields).await;
                self.children_looked_at().await;
            }
            (["forget", child], _) => {
                let child = child.to_string();
                self.w.store.forgotten.lock().unwrap().insert(child);
                self.children_looked_at().await;
            }
            ([node, "writes"], _) => {
                self.write_outputs(node, &fields);
            }
            ([node, "answers"], _) => {
                let (node, iter) = self.write_outputs(node, &fields);
                let lap = Some((node, iter));
                self.event("r1", "node_completed", lap, Value::Null).await;
            }
            ([kind], _) if kind.starts_with("run_") || kind.starts_with("loop_") => {
                self.event("r1", kind, None, fields).await
            }
            ([node], _) => answer = self.complete(node, &fields).await,
            ([kind, node], _) => {
                let (node, iter) = node.split_once('#').unwrap();
                let lap = Some((node, iter.parse().unwrap()));
                self.event("r1", kind, lap, fields).await;
            }
            _ => panic!("{told}: no such gesture"),
        }
        self.finished().await;
        let Some(answer) = answer else {
            return String::new();
        };
        let status = answer.status().as_u16();
        let sent_as = answer.headers().get("content-type").cloned();
        let body = axum::body::to_bytes(answer.into_body(), usize::MAX);
        let body = body.await.unwrap();
        // The pages and the command line read an answer by what it says it is.
        if body.starts_with(b"{") {
            assert_eq!(sent_as.unwrap(), "application/json", "{told}");
        }
        format!("  answered {status} {}\n", String::from_utf8_lossy(&body))
    }

    /// Boxed, as the daemon's own dispatch: these futures overflow a debug build's small stack.
    async fn command(&self, command: Value) -> Response {
        let request: RunCommandRequest = serde_json::from_value(command).unwrap();
        let runs = &self.w.runs;
        Box::pin(runs.run_command(&self.actor, "r1".into(), request)).await
    }

    async fn button(&self, name: &str, node: &str, fields: &Value) -> Response {
        let (runs, actor) = (&self.w.runs, &self.actor);
        let (run_id, node_id) = ("r1".to_string(), node.to_string());
        let reason = fields["reason"].as_str().unwrap_or_default().to_string();
        let run = project(&self.w.store.events.lock().unwrap());
        let iter = run.and_then(|run| run.nodes.get(node).map(|n| n.iter));
        match name {
            // The item of a collection to play again, when the gesture names one.
            "retry" => {
                let iter = fields["iter"].as_i64();
                let retry = RetryNode {
                    run_id,
                    node_id,
                    iter,
                };
                Box::pin(runs.retry_node(actor, retry)).await
            }
            "stop" => Box::pin(runs.stop_node(actor, StopNode { run_id, node_id })).await,
            "start" => Box::pin(runs.start_node(actor, StartNode { run_id, node_id })).await,
            "preview" => {
                let iter = fields["iter"].as_i64();
                Box::pin(retry_preview(runs, run_id, node_id, iter)).await
            }
            "done" => {
                let done = CompleteNode {
                    run_id,
                    node_id,
                    iter: iter.unwrap_or(1),
                    auto: false,
                };
                Box::pin(runs.complete_node(actor, done)).await
            }
            "release" => {
                let release = ReleaseCompletion {
                    run_id,
                    node_id,
                    iter,
                };
                Box::pin(runs.release_completion(actor, release)).await
            }
            "fail" => {
                let failed = FailNode {
                    run_id,
                    node_id,
                    iter,
                    reason,
                };
                Box::pin(runs.fail_node(actor, failed)).await
            }
            _ => {
                let skip = SkipNode {
                    run_id,
                    node_id,
                    iter,
                    reason,
                };
                Box::pin(runs.skip_node(actor, skip)).await
            }
        }
    }

    /// Changes what the instance is set to.
    pub fn defaults(&self, change: impl FnOnce(&mut InstanceDefaults)) {
        let mut defaults = self.w.settings.defaults.lock().unwrap();
        change(defaults.get_or_insert_default());
    }

    fn cost(&self, region: &str, usd: &str, known: &str) {
        let cost = LoopCost {
            usd: usd.parse().ok(),
            estimated: ["estimated", "partial"].contains(&known),
            partial: known == "partial",
            unpriced_models: Vec::new(),
            unavailable_reasons: Vec::new(),
            executions: 2,
            readable_executions: 2,
            members: Vec::new(),
            cap_usd: None,
        };
        self.w
            .disk
            .loops
            .lock()
            .unwrap()
            .insert(region.into(), cost);
    }

    /// The running lap of `node`, its outputs written with `fields`.
    fn write_outputs<'a>(&self, node: &'a str, fields: &Value) -> (&'a str, i64) {
        let run = state(&self.w, "r1");
        let (node_id, iter) = match node.split_once('#') {
            Some((node, iter)) => (node, iter.parse().unwrap()),
            None => (node, run.nodes.get(node).map_or(1, |n| n.iter)),
        };
        let laps = run.nodes.get(node_id).map(|n| n.iterations.as_slice());
        let lap = laps.unwrap_or_default().iter().find(|l| l.iter == iter);
        let status = lap.map(|lap| &lap.status);
        let waits = status == Some(&NodeStatus::AwaitingUser);
        let runs = waits || status == Some(&NodeStatus::Running);
        assert!(runs, "{node_id}#{iter} is {status:?}");
        let node = run.node_defs.iter().find(|n| n.id == node_id).unwrap();
        for port in &node.outputs {
            let lap = format!(".pdo/artifacts/{node_id}/iter-{iter}/{}", port.name);
            let dir = worktree(&self.w, "r1").join(lap);
            std::fs::create_dir_all(&dir).unwrap();
            // `{"port": {fields}}` when the ports do not say the same.
            let own = fields.get(&port.name).filter(|f| f.is_object());
            let fields = own.unwrap_or(fields);
            let head = if fields.is_null() {
                String::new()
            } else {
                format!("---\n{fields}\n---\n")
            };
            std::fs::write(dir.join("output.md"), format!("{head}{node_id}\n")).unwrap();
        }
        (node_id, iter)
    }

    /// The answer to a node that says it is done, when it is refused.
    async fn complete(&self, node: &str, fields: &Value) -> Option<Response> {
        let (node_id, iter) = self.write_outputs(node, fields);
        let complete = CompleteNode {
            run_id: "r1".into(),
            node_id: node_id.into(),
            iter,
            auto: false,
        };
        let answer = self.w.runs.complete_node(&self.actor, complete);
        let answer = answer.await;
        if answer.status() == 200 {
            return None;
        }
        self.children_looked_at().await;
        Some(answer)
    }

    /// The inputs the prompt of a node names, shortened, after the item of a lap of a collection. The
    /// Run's own prompt goes without saying.
    fn reads(&self, node: &str, iter: i64) -> String {
        let pdo = worktree(&self.w, "r1").join(".pdo");
        let prompt = pdo.join(format!("prompts/{node}-iter-{iter}.md"));
        let prompt = std::fs::read_to_string(prompt).unwrap_or_default();
        let item = prompt.split_once("collection fan-out (").map(|(_, lap)| {
            let (place, lap) = lap.split_once(')').unwrap();
            let item = lap.split_once("- `current_item`: ").unwrap().1;
            format!("\n     item {place}: {}", item.lines().next().unwrap())
        });
        let inputs = prompt.split("## Inputs\n").nth(1).unwrap_or_default();
        let inputs = inputs.split("\n## ").next().unwrap();
        let lines = inputs.lines().filter(|line| {
            let line = line.trim_start();
            line.starts_with("- ") && !line.contains("/_input/")
        });
        let short = |line: &str| {
            line.replace(&format!("{}/artifacts/", pdo.display()), "")
                .replace("/output.md", "")
                .replace("/iter-", "#")
                .replace('`', "")
        };
        // A path the prompt gives and nothing wrote, or nothing in it, is the one mistake a reader
        // would not see.
        let written = |line: &str| {
            let path = line.split([' ', '`']).find(|word| word.starts_with('/'));
            let filled =
                |path| std::fs::metadata(path).is_ok_and(|file| file.is_dir() || file.len() > 0);
            path.is_none_or(filled)
        };
        let lines = lines.map(|line| {
            let missing = if written(line) { "" } else { " (NO SUCH FILE)" };
            format!("\n     {}{missing}", short(line))
        });
        item.into_iter().chain(lines).collect()
    }

    /// The events added since `seen`, one per line, and the status when the Run does not run.
    fn since(&self, seen: &mut usize) -> String {
        let events = self.w.store.events.lock().unwrap().clone();
        let mut out = String::new();
        // The nodes a Retry throws away come in no order.
        let mut thrown = Vec::new();
        for event in events[*seen..].iter().filter(|event| event.run_id == "r1") {
            if event.kind == EventKind::NodeInvalidated {
                let lap = |key| event.payload.as_ref()?.get(key)?.as_i64();
                let laps = match (lap("lap"), lap("from_lap")) {
                    (Some(item), _) => format!("#{item}"),
                    (_, Some(first)) => format!(" from lap {first}"),
                    _ => String::new(),
                };
                let node = event.node_id.as_deref().unwrap();
                thrown.push(format!("{node}{laps}"));
                continue;
            }
            tell_thrown(&mut out, &mut thrown);
            let mut line = json!(event.kind).as_str().unwrap().to_string();
            if let Some(node) = &event.node_id {
                line += &format!(" {node}");
            }
            if let Some(iter) = event.iter {
                line += &format!("#{iter}");
            }
            // How a node is launched is told by the tests of the launch.
            let quiet = [EventKind::NodeStarted, EventKind::NodeDelivered].contains(&event.kind);
            let mut payload = event.payload.clone().filter(|_| !quiet).unwrap_or_default();
            if let Some(fields) = payload.as_object_mut() {
                let actor = fields.remove("actor");
                if event.kind == EventKind::CommandIssued {
                    assert_eq!(actor, Some(json!(self.actor)), "{line}");
                }
                // What the machine had left when a session died.
                if let Some(host) = fields.get_mut("diagnostics") {
                    let host = host.as_object_mut().unwrap();
                    host.retain(|key, _| !key.ends_with("_kb"));
                }
                if !fields.is_empty() {
                    line += &format!(" {payload}");
                }
            }
            if event.kind == EventKind::NodeStarted {
                line += &self.reads(event.node_id.as_deref().unwrap(), event.iter.unwrap());
            }
            out += &format!("  {line}\n");
        }
        tell_thrown(&mut out, &mut thrown);
        // Nor do the nodes interrupted by one look at the sessions.
        let interrupted = |line: &str| line.starts_with("  node_interrupted ");
        let mut lines: Vec<_> = out.split_inclusive('\n').collect();
        for some in lines.chunk_by_mut(|a, b| interrupted(a) && interrupted(b)) {
            some.sort();
        }
        let mut out = lines.concat();
        *seen = events.len();
        let run = state(&self.w, "r1");
        let status = json!(run.status);
        if status != "running" {
            out += &format!("  ({})\n", status.as_str().unwrap());
        }
        out
    }
}

fn tell_thrown(out: &mut String, thrown: &mut Vec<String>) {
    if !thrown.is_empty() {
        thrown.sort();
        *out += &format!("  node_invalidated {}\n", thrown.join(", "));
        thrown.clear();
    }
}

/// Plays `play` on `graph`; fails with what it should read when it does not.
#[track_caller]
pub fn plays(graph: &'static str, play: &'static str) -> impl std::future::Future<Output = ()> {
    let caller = std::panic::Location::caller();
    async move {
        let played = Play::on(graph).await;
        let mut seen = 1;
        let mut told = String::new();
        let play: String = play
            .lines()
            .skip_while(|line| line.trim().is_empty())
            .map(|line| format!("{}\n", line.trim_end()))
            .collect();
        for line in play.lines() {
            if let Some(gesture) = line.strip_prefix("> ") {
                let answered = Box::pin(played.gesture(gesture)).await;
                let step = format!("{line}\n{}{answered}", played.since(&mut seen));
                print!("{step}");
                told += &step;
            }
        }
        let told = left_open(&told, &play);
        pretty_assertions::assert_str_eq!(told.trim_end(), play.trim_end(), "{caller}");
    }
}

/// `told`, without what follows on the lines that `play` ends with a `?`.
fn left_open(told: &str, play: &str) -> String {
    let mut expected = play.lines();
    let lines = told.lines().map(|line| {
        let open = expected.next().and_then(|line| line.strip_suffix('?'));
        match open.filter(|known| line.starts_with(known)) {
            Some(known) => format!("{known}?\n"),
            None => format!("{line}\n"),
        }
    });
    lines.collect()
}
