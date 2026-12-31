//! `recover_node` (« Reopen », CORE-763) on an agent whose work PDO refused,
//! and on a session its interruption left alive: who is told what, in which
//! session, and what starts afresh with a reason.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use pdo_session::application::ports::Tmux;
use pdo_session::domain::names::node_session_name;
use pdo_workspace::adapters::git::worktrees::{
    create_sub_worktree, create_worktree, sub_worktree_branch, sub_worktree_path,
    worktree_dir_for_run,
};
use pretty_assertions::assert_eq;
use serde_json::{json, Value};

use crate::harness::event_log::{project, Event, EventKind, NodeState, NodeStatus};
use crate::harness::*;
use crate::helpers::*;

const RUN: &str = "refused";
const CONVERSATION: &str = "9d3c3a61-0000-4000-8000-000000000763";

/// A session: which one it is, and its environment.
type Session = (usize, Vec<(String, String)>);

/// A tmux server in memory. A name in use is refused, as tmux does.
#[derive(Default)]
struct MemoryTmux {
    sessions: Mutex<BTreeMap<String, Session>>,
    created: Mutex<usize>,
    pasted: Mutex<Vec<(String, String)>>,
}

impl MemoryTmux {
    fn session(&self) -> Option<usize> {
        let name = node_session_name(RUN, "worker", 1);
        self.sessions.lock().unwrap().get(&name).map(|(n, _)| *n)
    }

    fn told(&self) -> Vec<String> {
        let pasted = self.pasted.lock().unwrap();
        pasted.iter().map(|(_, text)| text.clone()).collect()
    }
}

impl Tmux for MemoryTmux {
    fn socket(&self) -> &str {
        "pdo-test-memory"
    }
    fn session_path(&self) -> String {
        std::env::var("PATH").unwrap_or_default()
    }
    fn new_session(
        &self,
        name: &str,
        dir: &Path,
        script: &str,
        what: Option<&str>,
    ) -> anyhow::Result<()> {
        self.new_session_with_env(name, dir, script, what, &[])
    }
    fn new_session_with_env(
        &self,
        name: &str,
        _dir: &Path,
        _script: &str,
        _what: Option<&str>,
        env: &[(&str, &str)],
    ) -> anyhow::Result<()> {
        let mut sessions = self.sessions.lock().unwrap();
        anyhow::ensure!(!sessions.contains_key(name), "duplicate session: {name}");
        let mut created = self.created.lock().unwrap();
        *created += 1;
        let env = env.iter().map(|(k, v)| (k.to_string(), v.to_string()));
        sessions.insert(name.into(), (*created, env.collect()));
        Ok(())
    }
    fn session_env(&self, name: &str, var: &str) -> Option<String> {
        let sessions = self.sessions.lock().unwrap();
        let (_, env) = sessions.get(name)?;
        env.iter().find(|(k, _)| k == var).map(|(_, v)| v.clone())
    }
    fn kill(&self, name: &str) {
        self.sessions.lock().unwrap().remove(name);
    }
    fn session_exists(&self, name: &str) -> bool {
        self.sessions.lock().unwrap().contains_key(name)
    }
    fn server_alive(&self) -> Option<bool> {
        Some(true)
    }
    fn list_pdo_sessions(&self) -> HashSet<String> {
        self.sessions.lock().unwrap().keys().cloned().collect()
    }
    fn capture(&self, name: &str) -> Option<String> {
        self.session_exists(name).then(String::new)
    }
    fn leave_copy_mode(&self, _name: &str) {}
    fn send_keys(&self, _name: &str, _text: &str) {}
    fn paste(&self, name: &str, text: &str) {
        let pasted = (name.to_string(), text.to_string());
        self.pasted.lock().unwrap().push(pasted);
    }
    fn paste_without_enter(&self, _name: &str, _text: &str) -> bool {
        false
    }
    fn press_enter(&self, _name: &str) -> bool {
        false
    }
    fn send_keystroke(&self, _name: &str, _key: &pdo_harness::probes::Keystroke) -> bool {
        true
    }
    fn attach_argv(&self, _name: &str, _ignore_size: bool) -> Vec<String> {
        Vec::new()
    }
    fn attach_command(&self, _name: &str) -> String {
        String::new()
    }
    fn set_client_ignore_size(&self, _client_pid: u32, _ignore_size: bool) -> bool {
        false
    }
}

/// A Run whose `worker` is at work in a live session, its conversation on disk.
struct Worked {
    state: Arc<TestState>,
    tmux: Arc<MemoryTmux>,
    root: tempfile::TempDir,
    home: tempfile::TempDir,
    working_dir: PathBuf,
}

/// A harness whose `binary` the test chooses, resumed as `claude` is.
const GHOST: &str = r#"harnesses:
  ghost:
    binary: BINARY
    launch: ["exec", "BINARY", "--session-id {session_id}", "{prompt}"]
    resume: ["exec", "BINARY", "{resume}", "{prompt}"]
    resume_by_id: "--resume"
"#;

impl Worked {
    /// `worker` in the Run's worktree, on `harness`.
    async fn on(harness: &str) -> Self {
        let root = tempfile::tempdir().unwrap();
        let working_dir = worktree_dir_for_run(root.path(), RUN);
        std::fs::create_dir_all(&working_dir).unwrap();
        Self::started(root, working_dir, harness, json!({})).await
    }

    /// `worker` in a sub-worktree of its own, whose work conflicts with what
    /// the Run's branch received since.
    async fn in_conflict() -> Self {
        let root = tempfile::tempdir().unwrap();
        let repo = root.path();
        init_git_repo_for_refusal_tests(repo);
        let run_dir = worktree_dir_for_run(repo, RUN);
        let run_branch = format!("pdo/run-{RUN}");
        create_worktree(repo, &run_dir, &run_branch, "HEAD").unwrap();
        let own = sub_worktree_path(repo, RUN, "worker", 1);
        let own_branch = sub_worktree_branch(RUN, "worker", 1);
        let base = create_sub_worktree(repo, &own, &own_branch, &run_branch).unwrap();
        std::fs::write(run_dir.join("shared.txt"), "from the Run\n").unwrap();
        git_in(&run_dir, &["add", "shared.txt"]);
        git_in(&run_dir, &["commit", "-m", "another node"]);
        std::fs::write(own.join("shared.txt"), "from worker\n").unwrap();
        let isolated = json!({ "isolated_worktree": true, "base_sha": base });
        Self::started(root, own, "claude", isolated).await
    }

    async fn started(
        root: tempfile::TempDir,
        working_dir: PathBuf,
        harness: &str,
        extra: Value,
    ) -> Self {
        let home = tempfile::tempdir().unwrap();
        let encoded = pdo_harness::domain::claude_transcript::encode_working_dir(&working_dir);
        let project = home.path().join(".claude/projects").join(encoded);
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(project.join(format!("{CONVERSATION}.jsonl")), "{}\n").unwrap();

        let tmux = Arc::new(MemoryTmux::default());
        let build = Build {
            tmux: Some(tmux.clone()),
            home: Some(home.path().to_path_buf()),
            real_harnesses: harness == "ghost",
            ..Build::default()
        };
        let state = build_with(root.path().to_path_buf(), None, build).await;
        write_pipeline_with_frontmatter(root.path(), "p");
        let isolated = extra["isolated_worktree"] == true;
        let run = json!({
            "pipeline_name": "p",
            "node_defs": [{ "id": "worker", "node_type": "agent", "isolated_worktree": isolated,
                            "inputs": [], "outputs": [] }],
            "edges": [],
        });
        let run = seed_event(RUN, EventKind::RunStarted, None, None, Some(run));
        append_event(&state, &run).await.unwrap();
        let mut started = json!({
            "node_type": "agent", "harness": harness, "session_id": CONVERSATION, "attempt": 1,
        });
        for (key, value) in extra.as_object().unwrap() {
            started[key] = value.clone();
        }
        let worked = Self {
            state,
            tmux,
            root,
            home,
            working_dir,
        };
        worked.log(EventKind::NodeStarted, started).await;
        let session = node_session_name(RUN, "worker", 1);
        let env = [(pdo_session::domain::launch::ATTEMPT_ENV, "1")];
        let dir = &worked.working_dir;
        let created = worked
            .tmux
            .new_session_with_env(&session, dir, "", None, &env);
        created.unwrap();
        worked
    }

    async fn log(&self, kind: EventKind, payload: Value) {
        let event = seed_event(RUN, kind, Some("worker"), Some(1), Some(payload));
        append_event(&self.state, &event).await.unwrap();
    }

    async fn interrupted(&self, code: &str, detail: &str) {
        let reason = json!({ "reason": format!("{code}: {detail}"), "reason_code": code });
        self.log(EventKind::NodeInterrupted, reason).await;
    }

    /// Declares `ghost`, run by `binary`.
    fn ghost_is(&self, binary: &str) {
        self.declares("ghost", binary);
    }

    /// Declares `harness`, a built-in one included, run by `binary`.
    fn declares(&self, harness: &str, binary: &str) {
        let dir = self.home.path().join(".pdo/harnesses");
        std::fs::create_dir_all(&dir).unwrap();
        let declared = GHOST.replace("BINARY", binary).replace("ghost", harness);
        std::fs::write(dir.join("descriptors.yaml"), declared).unwrap();
    }

    /// Reopens twice, refused for `cause`: the node's banner says it, once.
    async fn reopen_refused(&self, cause: &str) {
        let interruptions = |events: Vec<Event>| {
            let died = events
                .iter()
                .filter(|e| e.kind == EventKind::NodeInterrupted);
            died.count()
        };
        let before = interruptions(self.events().await);
        for _ in 0..2 {
            let (status, body) = self.reopen().await;
            assert!(!status.is_success(), "{body}");
            assert_eq!(self.tmux.session(), None, "nothing started");
            let worker = self.worker().await;
            assert_eq!((worker.status, worker.iter), (NodeStatus::Interrupted, 1));
            let reason = worker.failure_reason.unwrap();
            assert!(reason.starts_with(cause), "{reason}");
        }
        assert_eq!(interruptions(self.events().await), before + 1);
    }

    fn session_dies(&self) {
        self.tmux.kill(&node_session_name(RUN, "worker", 1));
    }

    fn writes(&self, verdict: &str) {
        let output = format!("---\nverdict: {verdict}\n---\nx\n");
        write_artifact_for(self.root.path(), RUN, "worker", "review", &output);
    }

    async fn completes(&self) -> (StatusCode, Value) {
        let (status, _, body) = done_triplet(&self.state, RUN, "worker", "{}").await;
        // A completion granted answers in plain text.
        let answer = serde_json::from_str(&body).unwrap_or(Value::String(body));
        (status, answer)
    }

    /// Completes twice with a verdict its output does not allow.
    async fn outputs_refused(&self) {
        self.writes("MAYBE");
        for error in ["frontmatter_retry_pending", "frontmatter_retry_exhausted"] {
            assert_eq!(self.completes().await.1["error"], error);
        }
        assert_eq!(self.worker().await.status, NodeStatus::Interrupted);
        self.tmux.pasted.lock().unwrap().clear();
    }

    async fn reopen(&self) -> (StatusCode, Value) {
        let recover = json!({ "kind": "recover_node", "node_id": "worker", "iter": 1 });
        let (status, _, body) = command_triplet(&self.state, RUN, &recover.to_string()).await;
        (status, serde_json::from_str(&body).unwrap())
    }

    /// The reopening, by `mechanism`: its answer.
    async fn reopened(&self, mechanism: &str) -> Value {
        let (status, body) = self.reopen().await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["mechanism"], mechanism, "{body}");
        let worker = self.worker().await;
        assert_eq!((worker.status, worker.iter), (NodeStatus::Running, 1));
        body
    }

    async fn events(&self) -> Vec<Event> {
        load_events(&self.state.db, RUN).await.unwrap()
    }

    async fn worker(&self) -> NodeState {
        project(&self.events().await).unwrap().nodes["worker"].clone()
    }

    /// What the resumed agent reads first.
    fn first_message(&self) -> String {
        let file = ".pdo/prompts/worker-iter-1.resume.md";
        std::fs::read_to_string(self.working_dir.join(file)).unwrap()
    }
}

#[tokio::test]
async fn an_agent_alive_whose_outputs_were_refused_is_told_why_in_its_session() {
    let worked = Worked::on("claude").await;
    worked.outputs_refused().await;
    worked.reopened("live_session").await;

    assert_eq!(worked.tmux.session(), Some(1), "its own session lives on");
    let told = worked.tmux.told();
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].starts_with("[pdo-runtime]"), "{told:?}");
    assert!(told[0].contains("`review.verdict`"), "{told:?}");
    assert!(told[0].contains("PASS"), "the allowed values: {told:?}");

    // One more mistake costs a corrective message, not the node again.
    let (_, body) = worked.completes().await;
    assert_eq!(body["error"], "frontmatter_retry_pending", "{body}");
    assert_eq!(worked.tmux.told().len(), 2);

    worked.writes("PASS");
    let (status, body) = worked.completes().await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(worked.worker().await.status, NodeStatus::Completed);
}

#[tokio::test]
async fn at_the_session_cap_a_live_agent_is_told_nothing() {
    let worked = Worked::on("claude").await;
    worked.outputs_refused().await;
    let before = worked.events().await.len();
    saturate_session_cap(&worked.state).await;
    let (status, body) = worked.reopen().await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"], "session_cap_reached", "{body}");
    assert_eq!(worked.events().await.len(), before);
    assert_eq!(worked.tmux.told(), Vec::<String>::new());
    assert_eq!(worked.worker().await.status, NodeStatus::Interrupted);
}

#[tokio::test]
async fn a_dead_agent_whose_outputs_were_refused_is_resumed_knowing_why() {
    let worked = Worked::on("claude").await;
    worked.outputs_refused().await;
    worked.session_dies();
    worked.reopened("reattach").await;

    assert_eq!(worked.tmux.session(), Some(2));
    let first = worked.first_message();
    assert!(first.contains("conversation is intact"), "{first}");
    assert!(first.contains("`review.verdict`"), "{first}");
    assert!(first.ends_with("run `pdo complete` again."), "{first}");
}

/// The refusal stops the session in the background: a « Reopen » that comes
/// first keeps the one it resumed.
#[tokio::test]
async fn an_agent_whose_work_conflicts_is_resumed_merges_and_completes() {
    let worked = Worked::in_conflict().await;
    worked.writes("PASS");
    let (_, body) = worked.completes().await;
    assert_eq!(body["error"], "merge_conflict", "{body}");

    worked.reopened("reattach").await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(worked.tmux.session(), Some(2), "the resumed one lives");
    let first = worked.first_message();
    let conflict = format!("`pdo/run-{RUN}` in `shared.txt`.");
    assert!(first.contains(&conflict), "{first}");
    assert!(first.ends_with("run `pdo complete` again."), "{first}");

    // What the message asks for is what makes the completion pass.
    let own = &worked.working_dir;
    let merge = ["merge", "-X", "ours", &format!("pdo/run-{RUN}")];
    git_in(own, &merge);
    let (status, body) = worked.completes().await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(worked.worker().await.status, NodeStatus::Completed);
}

#[tokio::test]
async fn an_agent_whose_delivery_failed_is_resumed_with_the_error() {
    let worked = Worked::on("claude").await;
    worked.session_dies();
    worked
        .interrupted("delivery_failed", "could not deliver worker: push refused")
        .await;
    worked.reopened("reattach").await;
    let first = worked.first_message();
    assert!(first.contains("worker: push refused."), "{first}");
    assert!(first.ends_with("run `pdo complete` again."), "{first}");
}

/// tmux refused the resume (`duplicate session`) while the node turned
/// `running`: nobody was told anything.
#[tokio::test]
async fn a_session_another_interruption_left_alive_is_stopped_then_resumed() {
    let worked = Worked::on("claude").await;
    worked.interrupted("daemon_restarted", "gone").await;
    worked.reopened("reattach").await;

    assert_eq!(worked.tmux.session(), Some(2), "replaced");
    assert_eq!(worked.tmux.told(), Vec::<String>::new());
    let first = worked.first_message();
    assert!(first.ends_with("Then carry on where you were."), "{first}");
}

#[tokio::test]
async fn a_node_whose_harness_is_no_longer_known_restarts_and_says_why() {
    let worked = Worked::on("ghost").await;
    // The restart falls back to `claude`, which this machine may not have.
    worked.declares("claude", "sh");
    worked.session_dies();
    worked.interrupted("session_died", "gone").await;
    let body = worked.reopened("restart_with_artifacts").await;
    let reason = body["reason"].as_str().unwrap();
    assert!(reason.contains("no longer known: "), "{reason}");
    assert_eq!(body["spawned"], json!([{ "node_id": "worker", "iter": 1 }]));
}

/// The resume died at once and the node read « Session died ».
#[tokio::test]
async fn a_node_whose_harness_is_missing_says_so_and_loses_nothing() {
    let worked = Worked::on("ghost").await;
    worked.ghost_is("pdo-no-such-binary");
    worked.outputs_refused().await;
    worked.session_dies();
    let missing = "harness_binary_missing: node worker: harness `ghost` not found on Runner";
    worked.reopen_refused(missing).await;

    // Installed: its conversation goes on, told why its work was refused.
    worked.ghost_is("sh");
    worked.reopened("reattach").await;
    let first = worked.first_message();
    assert!(first.contains("`review.verdict`"), "{first}");
}

/// The restart was refused, but the node still read « Session died ».
#[tokio::test]
async fn a_node_whose_harness_is_unknown_says_so_until_another_is_chosen() {
    let worked = Worked::on("ghost").await;
    let pipeline = worked.root.path().join(".pdo/pipelines/p.yaml");
    let chosen = std::fs::read_to_string(&pipeline).unwrap();
    let on = |harness: &str| {
        let pinned = format!("type: agent\n    pin_harness: {harness}\n");
        std::fs::write(&pipeline, chosen.replace("type: agent\n", &pinned)).unwrap();
    };
    on("ghost");
    worked.session_dies();
    worked.interrupted("session_died", "gone").await;
    let unknown = "harness_unknown: node worker: unknown harness 'ghost'";
    worked.reopen_refused(unknown).await;

    // Another one, missing: the banner follows. Then one that is there.
    worked.ghost_is("pdo-no-such-binary");
    worked.reopen_refused("harness_binary_missing: ").await;
    worked.ghost_is("sh");
    worked.reopened("reattach").await;
}

/// PDO reads no conversation of `opencode`: it cannot tell there is none, but
/// a launch that failed left none.
#[tokio::test]
async fn a_node_whose_launch_failed_restarts_whatever_its_harness() {
    let worked = Worked::on("opencode").await;
    worked.session_dies();
    let missing = "node worker: `opencode` not found";
    worked.interrupted("harness_binary_missing", missing).await;
    let body = worked.reopened("restart_with_artifacts").await;
    let reason = body["reason"].as_str().unwrap();
    assert!(
        reason.starts_with("no conversation to resume: "),
        "{reason}"
    );
}
