//! Plays a Run of a pipeline in memory and tells what the scheduler decides after each gesture.
//!
//! The pipeline is written as in `src/domain/graph_text.rs`. The play is one gesture per `> ` line,
//! then the events it added to the Run's log. A node that starts is followed by what it reads,
//! `in: gen#1/out` for the port `out` of the first lap of `gen`.
//!
//! The gestures:
//!
//! - `> launch` starts the entry nodes, `> tick` is any later pass of the scheduler;
//! - `> check {"verdict": "FAIL"}` completes the running lap of a node with these fields in its
//!   outputs, `> worker#2` one lap among several, and `> check answers {…}` stops before anything is
//!   routed from that answer;
//! - `> {"kind": "end_region", …}` is a command of the operator, `> retry build` the button of a
//!   node (`start`, `stop`, `retry` and its `preview`) or what its agent says (`done`, `release`,
//!   `fail` and `skip` with a reason, `done build {"auto": true}` for the hook of its harness): each is
//!   followed by what it answers;
//! - `> node_failed build#1 {…}` and `> run_failed` are events that came from elsewhere;
//! - `> boss launches c1` starts a child Run from a node, `> child c1 run_failed` is an event of that
//!   Run, `> forget c1` erases it;
//! - `> cost fix 4.5` is what the loop has cost so far, `> cost fix 4.5 partial`, `> cost fix unknown`;
//! - `> cap 1` is how many sessions the instance runs at once;
//! - what happens on the machine is told by `machine.rs`, and in a repository by `repository.rs`.

use std::cell::Cell;
use std::future::Future;
use std::panic::Location;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::Request;
use axum::response::Response;
use axum::Extension;
use pdo_kernel::Actor;
use pdo_run::application::events::append_event;
use pdo_run::application::ports::InstanceDefaults;
use pdo_run::application::scheduler::advance::advance_run;
use pdo_run::domain::event::EventKind;
use pdo_run::domain::projection::project;
use pdo_run::domain::state::{LoopCost, NodeStatus};
use serde_json::{json, Value};
use tower::ServiceExt;

use crate::fakes::*;
use crate::graph_text::pipeline;
use crate::repository::Branches;

const BUTTONS: [&str; 8] = [
    "retry", "stop", "start", "preview", "done", "release", "fail", "skip",
];

/// One Run being played.
pub struct Play {
    pub w: World,
    /// The tasks alive when nothing is going on.
    at_rest: Cell<usize>,
    pub transcripts: Mutex<Vec<PathBuf>>,
    /// On a git repository only.
    pub branches: Option<Branches>,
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
        let transcripts = Mutex::default();
        Play {
            at_rest,
            w,
            transcripts,
            branches: None,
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

    pub async fn event(&self, run: &str, kind: &str, node: Option<(&str, i64)>, fields: Value) {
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
        if let Some(told) = self.on_the_files(&words).await {
            return told;
        }
        match (words.as_slice(), &fields) {
            (["launch" | "tick"], _) => advance_run(&self.w.runs, "r1").await,
            ([], command) => answer = Some(self.asks("POST", "commands", command).await),
            ([button, node], fields) if BUTTONS.contains(button) => {
                answer = Some(self.button(button, node, fields).await)
            }
            (["cap", cap], _) => self.defaults(|d| d.session_cap = Some(cap.parse().unwrap())),
            // The Runs of a parent cannot be asked for: all of them are read.
            (["no", "index"], _) => *self.w.store.unindexed.lock().unwrap() = true,
            (["cost", region, usd], _) => self.cost(region, usd, false),
            (["cost", region, usd, "partial"], _) => self.cost(region, usd, true),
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
            ([kind], _) if kind.starts_with("run_") => self.event("r1", kind, None, fields).await,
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
        let body = axum::body::to_bytes(answer.into_body(), usize::MAX);
        let body = body.await.unwrap();
        format!("  answered {status} {}\n", String::from_utf8_lossy(&body))
    }

    /// What the daemon answers to a request about this Run.
    async fn asks(&self, method: &str, path: &str, body: &Value) -> Response {
        let actor = Extension(Actor::LocalOperator);
        let router = pdo_run::router(self.w.runs.clone()).layer(actor);
        let request = Request::builder().method(method);
        let request = request.uri(format!("/runs/r1/{path}"));
        let request = if body.is_null() {
            request.body(Body::empty())
        } else {
            let request = request.header("content-type", "application/json");
            request.body(Body::from(body.to_string()))
        };
        router.oneshot(request.unwrap()).await.unwrap()
    }

    async fn button(&self, name: &str, node: &str, fields: &Value) -> Response {
        if name == "preview" {
            let path = format!("nodes/{node}/retry/preview");
            return self.asks("GET", &path, fields).await;
        }
        let mut fields = fields.clone();
        // The agent of a node says which lap it works on.
        if ["done", "fail", "skip"].contains(&name) {
            if fields.is_null() {
                fields = json!({});
            }
            let run = project(&self.w.store.events.lock().unwrap());
            let lap = run.and_then(|run| run.nodes.get(node).map(|n| n.iter));
            fields["iter"] = json!(lap);
        }
        self.asks("POST", &format!("nodes/{node}/{name}"), &fields)
            .await
    }

    /// Changes what the instance is set to.
    pub fn defaults(&self, change: impl FnOnce(&mut InstanceDefaults)) {
        let mut defaults = self.w.settings.defaults.lock().unwrap();
        change(defaults.get_or_insert_default());
    }

    fn cost(&self, region: &str, usd: &str, partial: bool) {
        let cost = LoopCost {
            usd: usd.parse().ok(),
            estimated: partial,
            partial,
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
        let done = format!("nodes/{node_id}/done");
        let answer = self.asks("POST", &done, &json!({ "iter": iter })).await;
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
        // A path the prompt gives and nothing wrote is the one mistake a reader would not see.
        let written = |line: &str| {
            let path = line.split([' ', '`']).find(|word| word.starts_with('/'));
            path.is_none_or(|path| std::path::Path::new(path).exists())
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
                thrown.extend(event.node_id.clone());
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
            let quiet = event.kind == EventKind::NodeStarted;
            let mut payload = event.payload.clone().filter(|_| !quiet).unwrap_or_default();
            Play::conflicts_only(&mut payload);
            if let Some(fields) = payload.as_object_mut() {
                fields.remove("actor");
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
        out += &self.delivered();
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
pub fn plays(graph: &'static str, play: &'static str) -> impl Future<Output = ()> {
    let caller = Location::caller();
    async move { Play::on(graph).await.reads_as(play, caller).await }
}

/// The same, on a git repository: `repository.rs` says what more may be told.
#[track_caller]
pub fn plays_on_git(graph: &'static str, play: &'static str) -> impl Future<Output = ()> {
    let caller = Location::caller();
    async move { Play::on_git(graph).await.reads_as(play, caller).await }
}

impl Play {
    async fn reads_as(&self, play: &str, caller: &Location<'_>) {
        let mut seen = 1;
        let mut told = String::new();
        let play: String = play
            .lines()
            .skip_while(|line| line.trim().is_empty())
            .map(|line| format!("{}\n", line.trim_end()))
            .collect();
        for line in play.lines() {
            if let Some(gesture) = line.strip_prefix("> ") {
                let answered = Box::pin(self.gesture(gesture)).await;
                let step = format!("{line}\n{}{answered}", self.since(&mut seen));
                let step = self.in_words(&step);
                print!("{step}");
                told += &step;
            }
        }
        pretty_assertions::assert_str_eq!(told.trim_end(), play.trim_end(), "{caller}");
    }
}
