//! Layer 3a: a Run works on its own copy of the pipeline, made at launch in
//! `<run-id>/pipeline.yaml` and `<run-id>/pipeline.prompts/` (#28). Two paths
//! start from that copy, each followed here on one daemon and two Runs: an
//! edit of the files makes the Run advance over the new graph, and « Overwrite
//! default pipeline » is the one way the copy reaches the shared pipeline
//! (ADR-0085).

use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::StreamExt;
use reqwest::Method;
use serde_json::{json, Value};

use crate::common::{flow, ws_text, TestDaemon};

const NAME: &str = "run-edit-test";
const PROMPT: &str = "You are a planner. Plan the task.\n";

/// `start -> planner`, then the other `agents`, each fed by the planner. None of them leads to `End`.
fn pipeline(version: &str, agents: &[&str]) -> String {
    let mut nodes = String::new();
    let mut edges = String::new();
    for (i, id) in agents.iter().enumerate() {
        let (from, port) = if i == 0 {
            ("start", "user_prompt")
        } else {
            ("planner", "plan")
        };
        nodes.push_str(&format!(
            "  - id: {id}\n    name: {id}\n    type: agent\n    isolated_worktree: false\n    \
             inputs:\n      - name: {port}\n    outputs:\n      - name: plan\n"
        ));
        edges.push_str(&format!(
            "  - source: {{ node: {from}, port: {port} }}\n    target: {{ node: {id}, port: {port} }}\n"
        ));
    }
    format!(
        "name: {NAME}\nversion: \"{version}\"\nnodes:\n  - id: start\n    name: Start\n    \
         type: start\n    outputs:\n      - name: user_prompt\n{nodes}  - id: end\n    name: End\n    \
         type: end\n    inputs:\n      - name: result\nedges:\n{edges}"
    )
}

fn seed(repo: &Path) -> anyhow::Result<()> {
    let prompts = repo.join(format!(".pdo/pipelines/{NAME}.prompts"));
    std::fs::create_dir_all(&prompts)?;
    std::fs::write(
        repo.join(format!(".pdo/pipelines/{NAME}.yaml")),
        pipeline("1.0", &["planner", "implementer"]),
    )?;
    std::fs::write(prompts.join("planner.md"), PROMPT)?;
    flow::git_init(repo)
}

/// One Run of the pipeline, its files and its routes.
struct Run<'a> {
    daemon: &'a TestDaemon,
    id: String,
}

impl<'a> Run<'a> {
    async fn launch(daemon: &'a TestDaemon) -> Run<'a> {
        let id = flow::create_run(daemon, NAME).await;
        Run { daemon, id }
    }

    fn dir(&self) -> PathBuf {
        self.daemon.repo_root().join(".pdo/runs").join(&self.id)
    }

    /// The version and the planner's prompt of the copy, as the Run's page reads them.
    async fn copy(&self) -> (bool, String) {
        let body = self
            .daemon
            .get_json(&format!("/runs/{}/pipeline", self.id))
            .await;
        let on_disk = std::fs::read_to_string(self.dir().join("pipeline.yaml")).unwrap();
        let prompt = body["prompts"]["planner"].as_str().unwrap_or_default();
        (
            on_disk == pipeline("1.0", &["planner", "implementer"]),
            prompt.to_string(),
        )
    }

    async fn command(&self, body: Value) {
        let (status, answer) = send(
            self.daemon,
            Method::POST,
            &format!("/runs/{}/commands", self.id),
            Some(body),
        )
        .await;
        assert!(
            (200..300).contains(&status),
            "command refused: {status} {answer}"
        );
    }

    async fn complete_planner(&self) {
        let port = self
            .dir()
            .join("worktree/.pdo/artifacts/planner/iter-1/plan");
        std::fs::create_dir_all(&port).unwrap();
        std::fs::write(port.join("output.md"), "# Plan\nDo the thing.").unwrap();
        self.command(json!({ "kind": "mark_node_done", "node_id": "planner", "iter": 1 }))
            .await;
    }

    /// The warning shown before the overwrite, without the ids of the Triggers.
    async fn preview(&self) -> Value {
        let (status, mut body) = send(
            self.daemon,
            Method::GET,
            &format!("/runs/{}/pipeline/overwrite-preview", self.id),
            None,
        )
        .await;
        assert_eq!(status, 200, "preview: {body}");
        for trigger in body["triggers"].as_array_mut().unwrap() {
            assert!(trigger["id"].is_string());
            *trigger = json!([trigger["name"], trigger["enabled"]]);
        }
        json!([
            body["pipeline_id"],
            body["pipeline_exists"],
            body["modified_since_launch"],
            body["triggers"]
        ])
    }

    async fn overwrite(&self) -> (u16, Value) {
        send(
            self.daemon,
            Method::POST,
            &format!("/runs/{}/pipeline/overwrite-default", self.id),
            None,
        )
        .await
    }
}

async fn send(
    daemon: &TestDaemon,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> (u16, Value) {
    let mut request = reqwest::Client::new().request(method, format!("{}{path}", daemon.url()));
    if let Some(body) = body {
        request = request.json(&body);
    }
    let answer = request.send().await.unwrap();
    (
        answer.status().as_u16(),
        answer.json().await.unwrap_or_default(),
    )
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// What the daemon announced about pipelines and started nodes, one line each.
struct Announced {
    socket: Socket,
    lines: Vec<String>,
}

impl Announced {
    async fn on(daemon: &TestDaemon) -> Self {
        let socket = daemon.connect_ws().await.unwrap();
        Announced {
            socket,
            lines: vec![],
        }
    }

    /// Reads one message.
    async fn read(&mut self) {
        let message = self
            .socket
            .next()
            .await
            .expect("the socket stays open")
            .unwrap();
        let value: Value =
            serde_json::from_str(ws_text(&message).unwrap_or("null")).unwrap_or_default();
        let event = &value["event"];
        let said = |v: &Value| v.as_str().unwrap_or_default().to_string();
        if value["type"] == "pipeline_changed" {
            self.lines
                .push(format!("shared {} changed", said(&value["pipeline_id"])));
        } else if event["kind"] == "pipeline_modified" {
            let (kind, path) = (
                said(&event["payload"]["kind"]),
                said(&event["payload"]["path"]),
            );
            self.lines
                .push(format!("{} {kind} {path}", said(&event["run_id"])));
        } else if event["kind"] == "node_started" {
            self.lines.push(format!(
                "{} starts {}",
                said(&event["run_id"]),
                said(&event["node_id"])
            ));
        }
    }

    /// Reads what is already there: a line found after `from` is newer than this call.
    async fn now(&mut self) -> usize {
        while tokio::time::timeout(Duration::from_millis(50), self.read())
            .await
            .is_ok()
        {}
        self.lines.len()
    }

    /// Reads until `line` was announced, after `from`.
    async fn until(&mut self, from: usize, line: &str) {
        // The budget covers a loaded machine (#784): it bounds a failure, a success never waits for it.
        let read = async {
            while !self.lines[from..].iter().any(|l| l == line) {
                self.read().await;
            }
        };
        let waited = tokio::time::timeout(Duration::from_secs(20), read).await;
        assert!(
            waited.is_ok(),
            "never announced: {line}\nannounced: {:#?}",
            self.lines
        );
    }
}

#[tokio::test]
async fn an_edit_of_a_runs_copy_makes_that_run_advance_over_the_new_graph() {
    let tmux = std::process::Command::new("tmux").arg("-V").output();
    if !tmux.is_ok_and(|out| out.status.success()) {
        eprintln!("tmux not on PATH: skipping");
        return;
    }
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let mut announced = Announced::on(&daemon).await;
    let (grown, cut) = (Run::launch(&daemon).await, Run::launch(&daemon).await);
    for run in [&grown, &cut] {
        assert_eq!(
            run.copy().await,
            (true, PROMPT.to_string()),
            "the copy made at launch"
        );
        announced
            .until(0, &format!("{} starts planner", run.id))
            .await;
    }
    let file = |run: &Run, kind: &str, name: &str| {
        format!("{} {kind} {}", run.id, run.dir().join(name).display())
    };
    let (yaml, prompt) = ("pipeline.yaml", "pipeline.prompts/planner.md");

    // Two files that are not the pipeline (#43), a prompt, and a node taken out of the other Run.
    let edit = announced.now().await;
    std::fs::write(grown.dir().join("README.md"), "# Unrelated\n").unwrap();
    std::fs::write(grown.dir().join("config.yaml"), "key: value\n").unwrap();
    std::fs::write(grown.dir().join(prompt), "You are an EDITED planner.\n").unwrap();
    std::fs::write(cut.dir().join(yaml), pipeline("1.0", &["planner"])).unwrap();
    announced.until(edit, &file(&grown, "prompt", prompt)).await;
    announced.until(edit, &file(&cut, "yaml", yaml)).await;

    // The Run that lost its node goes first: the other one, on the same gesture, shows the
    // scheduler had its turn.
    cut.complete_planner().await;
    grown.complete_planner().await;
    announced
        .until(0, &format!("{} starts implementer", grown.id))
        .await;

    // A node added below a finished one starts by itself, and the Run shows the new graph at once.
    let grew = announced.now().await;
    let graph = pipeline("1.0", &["planner", "implementer", "reviewer"]);
    std::fs::write(grown.dir().join(yaml), graph).unwrap();
    let state = daemon.get_json(&format!("/runs/{}", grown.id)).await;
    let nodes: Vec<_> = state["node_defs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].clone())
        .collect();
    assert_eq!(
        json!(nodes),
        json!(["start", "planner", "implementer", "reviewer", "end"])
    );
    assert_eq!(
        state["edges"].as_array().unwrap().len(),
        3,
        "{}",
        state["edges"]
    );
    announced.until(grew, &file(&grown, "yaml", yaml)).await;
    announced
        .until(grew, &format!("{} starts reviewer", grown.id))
        .await;

    // One edit the watcher hears of once: moved into place as many editors do, on a file nobody
    // reads or writes any more. (It also hears of each reading, the daemon's own included.)
    let moved = announced.now().await;
    let aside = daemon.repo_root().join("aside.md");
    std::fs::write(&aside, "You are a planner nobody asks any more.\n").unwrap();
    std::fs::rename(&aside, cut.dir().join(prompt)).unwrap();
    announced.until(moved, &file(&cut, "prompt", prompt)).await;

    // Scoped kill: this daemon's tmux server only, never the user's default.
    let _ = std::process::Command::new("tmux")
        .args(["-L", &daemon.tmux_socket(), "kill-server"])
        .output();

    // Nothing else started, in the cut Run above all, and nothing was said of the unrelated files. (The
    // copy made at launch may be announced too, once per file.)
    let copies = [&grown, &cut]
        .map(|run| [file(run, "yaml", yaml), file(run, "prompt", prompt)])
        .concat();
    announced.lines.retain(|line| !copies.contains(line));
    let started = [
        (&grown, "implementer"),
        (&grown, "planner"),
        (&grown, "reviewer"),
        (&cut, "planner"),
    ];
    let mut expected = started.map(|(run, node)| format!("{} starts {node}", run.id));
    expected.sort();
    announced.lines.sort();
    assert_eq!(announced.lines, expected);
}

#[tokio::test]
async fn a_runs_copy_reaches_the_shared_pipeline_only_by_overwriting_it() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let (edited, other) = (Run::launch(&daemon).await, Run::launch(&daemon).await);
    let pipelines = daemon.repo_root().join(".pdo/pipelines");
    let prompts = pipelines.join(format!("{NAME}.prompts"));
    let shared = || async {
        let body = daemon.get_json(&format!("/pipelines/{NAME}")).await;
        let yaml = std::fs::read_to_string(pipelines.join(format!("{NAME}.yaml"))).unwrap();
        (
            yaml,
            body["prompts"]["planner"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
        )
    };
    let at_launch = (
        pipeline("1.0", &["planner", "implementer"]),
        PROMPT.to_string(),
    );

    // « Save for this run » writes the copy of that Run, and nothing else.
    const EDITED: &str = "You are an EDITED planner.\n";
    let yaml = pipeline("3.0", &["planner", "implementer"]);
    let save = json!({ "yaml": yaml, "prompts": { "planner": EDITED } });
    let (status, answer) = send(
        &daemon,
        Method::PUT,
        &format!("/runs/{}/pipeline", edited.id),
        Some(save),
    )
    .await;
    assert_eq!(status, 200, "save for the run: {answer}");
    assert_eq!(edited.copy().await, (false, EDITED.to_string()));
    assert_eq!(
        other.copy().await,
        (true, PROMPT.to_string()),
        "the other Run keeps its copy"
    );
    assert_eq!(
        shared().await,
        at_launch,
        "the shared pipeline did not move"
    );

    // The warning names the Triggers that fire the pipeline, and an edit made since the launch.
    assert_eq!(edited.preview().await, json!([NAME, true, false, []]));
    let trigger = json!({
        "name": "Nightly planner", "pipeline_id": NAME, "cron": "0 4 * * *",
        "input_template": "x", "target_repo": daemon.target_repo(),
    });
    assert_eq!(
        send(&daemon, Method::POST, "/triggers", Some(trigger))
            .await
            .0,
        201
    );
    assert_eq!(
        edited.preview().await,
        json!([NAME, true, false, [["Nightly planner", true]]])
    );
    let colleague = async |prompt: &str| {
        let theirs = json!({ "yaml": at_launch.0, "prompts": { "planner": prompt } });
        let path = format!("/pipelines/{NAME}");
        let (status, answer) = send(&daemon, Method::PUT, &path, Some(theirs)).await;
        assert_eq!(status, 200, "a colleague's edit: {answer}");
    };
    colleague("A colleague's.\n").await;
    assert_eq!(
        edited.preview().await,
        json!([NAME, true, true, [["Nightly planner", true]]])
    );

    // The overwrite takes the whole copy, drops the prompt of a node it does not have, and is announced.
    std::fs::write(prompts.join("gone.md"), "a node the copy never had").unwrap();
    let mut announced = Announced::on(&daemon).await;
    let (status, answer) = edited.overwrite().await;
    assert_eq!(
        (status, &answer["pipeline_id"]),
        (200, &json!(NAME)),
        "{answer}"
    );
    announced.until(0, &format!("shared {NAME} changed")).await;
    let overwritten = (yaml, EDITED.to_string());
    assert_eq!(shared().await, overwritten);
    let left: Vec<_> = std::fs::read_dir(&prompts)
        .unwrap()
        .map(|f| f.unwrap().file_name())
        .collect();
    assert_eq!(left, ["planner.md"], "the orphan prompt is pruned");
    assert!(
        !pipelines.join("prompts").exists(),
        "nothing in the former prompts folder"
    );
    // Its own write is not a colleague's change.
    assert_eq!(
        edited.preview().await,
        json!([NAME, true, false, [["Nightly planner", true]]])
    );

    // An archived Run lost its copy: it can no longer overwrite what a colleague wrote since.
    colleague("A colleague's, later.\n").await;
    let theirs = shared().await;
    assert_ne!(theirs, overwritten);
    edited.command(json!({ "kind": "cleanup_run" })).await;
    daemon.teardowns_settled().await;
    assert!(!edited.dir().exists(), "the copy goes with the Run");
    assert_eq!(edited.overwrite().await.0, 409);
    assert_eq!(shared().await, theirs);

    // A deleted pipeline is said so, and does not come back.
    std::fs::remove_file(pipelines.join(format!("{NAME}.yaml"))).unwrap();
    assert_eq!(other.preview().await[1], false);
    assert_eq!(other.overwrite().await.0, 404);
    assert!(!pipelines.join(format!("{NAME}.yaml")).exists());
}
