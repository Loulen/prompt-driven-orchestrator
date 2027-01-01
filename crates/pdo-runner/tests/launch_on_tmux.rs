//! Stage 3 (ADR-0080): the launch of a Tentative by the embedded Runner — the
//! one a provided Runner runs too — against a real tmux server, on a private
//! socket of its own. A Tentative never adopts the session of another
//! (ADR-0050 §2): its session carries its attempt from its creation, and its
//! launch first stops every live session of an earlier Tentative of its node.
//! A resume goes through the same guard: a node resumed after the loss of its
//! Runner is a new Tentative of its iteration (ADR-0133).

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use pdo_runner::adapters::embedded::{EmbeddedOptions, EmbeddedRunner};
use pdo_runner::application::transport::Discard;
use pdo_runner::application::{LaunchError, Runner};
use pdo_runner::domain::contract::{AttemptKey, Iterations, NodeCommand, NodeTail, ResumeCommand};
use pdo_sandbox::application::ports::{BoxFuture, SandboxProfileRepository, StoreError};
use pdo_sandbox::domain::profile::draft::ProfileDraft;
use pdo_sandbox::domain::profile::ProfileDiff;
use pdo_session::adapters::tmux::TmuxCli;
use pdo_session::application::ports::Tmux;
use pdo_session::domain::names::node_session_name;

const RUN: &str = "20261209-000000-abc0001";

struct NoProfiles;

impl SandboxProfileRepository for NoProfiles {
    fn get<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<Option<ProfileDiff>, StoreError>> {
        Box::pin(async { Ok(None) })
    }
    fn list(&self) -> BoxFuture<'_, Result<Vec<ProfileDiff>, StoreError>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn upsert<'a>(
        &'a self,
        _: &'a str,
        _: &'a ProfileDraft,
    ) -> BoxFuture<'a, Result<ProfileDiff, StoreError>> {
        Box::pin(async { Err(StoreError("read-only".into())) })
    }
    fn delete<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<bool, StoreError>> {
        Box::pin(async { Ok(false) })
    }
}

/// An embedded Runner over a private tmux socket, killed with its server
/// when the test ends.
struct Bench {
    tmux: Arc<TmuxCli>,
    runner: Arc<EmbeddedRunner>,
    dir: tempfile::TempDir,
    /// The Runner's home: its Runs' private folders, never the user's.
    _home: tempfile::TempDir,
}

impl Bench {
    fn new(tag: &str) -> Self {
        Self::with_tail(tag, None)
    }

    /// A bench whose agent sessions run `tail` instead of their harness (the
    /// per-daemon test seam): what a resumed session runs here.
    fn with_tail(tag: &str, tail: Option<String>) -> Self {
        let home = tempfile::tempdir().unwrap();
        let tmux = Arc::new(TmuxCli::on_socket(format!(
            "pdo-runner-it-{tag}-{}",
            std::process::id()
        )));
        let runner = EmbeddedRunner::new(
            tmux.clone(),
            Arc::new(NoProfiles),
            Arc::new(Discard),
            EmbeddedOptions {
                daemon_port: 1,
                tmux_cmd_override: tail,
                sandbox_home_override: Some(home.path().to_path_buf()),
                ..EmbeddedOptions::default()
            },
        );
        Self {
            tmux,
            runner,
            dir: tempfile::tempdir().unwrap(),
            _home: home,
        }
    }

    /// Launch Tentative `(run, node, iter, attempt)` of a node whose
    /// iterations follow one another: a script that writes the attempt it was
    /// exported, then waits.
    fn launch(
        &self,
        run: &str,
        node: &str,
        iter: i64,
        attempt: u32,
    ) -> Result<String, LaunchError> {
        self.launch_with(run, node, iter, attempt, Iterations::InSequence)
    }

    /// [`Self::launch`], its node's iterations following `iterations`.
    fn launch_with(
        &self,
        run: &str,
        node: &str,
        iter: i64,
        attempt: u32,
        iterations: Iterations,
    ) -> Result<String, LaunchError> {
        let session = node_session_name(run, node, iter);
        let seen = self.seen(node, iter, attempt);
        let command = NodeCommand {
            key: AttemptKey::new(run, node, iter, attempt),
            session: session.clone(),
            repo: self.dir.path().to_path_buf(),
            branch: None,
            secondary_repos: vec![],
            profile: None,
            skills: vec![],
            working_dir: self.dir.path().to_path_buf(),
            prompt: format!("echo \"$PDO_ATTEMPT\" > '{}'; sleep 60", seen.display()),
            tail: NodeTail::Script {
                timeout_secs: 120,
                env: vec![],
            },
            sandbox: None,
            turn_end_hook: false,
            interactive: false,
            session_env: vec![],
            iterations,
            hosted: None,
            unopened: Some(self.unopened(&session)),
        };
        self.runner.launch_node(&command).map(|_| session)
    }

    /// Resume Tentative `(RUN, node, iter, attempt)` on its conversation, as a
    /// Relaunch after the loss of its Runner does (ADR-0133).
    fn resume(&self, node: &str, iter: i64, attempt: u32) -> anyhow::Result<String> {
        let session = node_session_name(RUN, node, iter);
        let command = ResumeCommand {
            key: AttemptKey::new(RUN, node, iter, attempt),
            session: session.clone(),
            working_dir: self.dir.path().to_path_buf(),
            harness: Box::new(pdo_harness::registry::claude()),
            effort: None,
            session_id: Some("sid".into()),
            sandbox: None,
            turn_end_hook: false,
            interactive: false,
            session_env: vec![],
            message: None,
            model: None,
            hosted: None,
        };
        let resumed = self.runner.resume_node(&command).map(|()| session);
        resumed.map_err(|e| anyhow::anyhow!("{e}"))
    }

    /// The file that says `session` never opened.
    fn unopened(&self, session: &str) -> std::path::PathBuf {
        self.dir.path().join(format!("it's {session}"))
    }

    /// Where Tentative `(node, iter, attempt)` writes the attempt it saw.
    fn seen(&self, node: &str, iter: i64, attempt: u32) -> std::path::PathBuf {
        self.dir
            .path()
            .join(format!("{node}-{iter}-{attempt}.seen"))
    }

    fn attempt_of(&self, session: &str) -> Option<String> {
        self.tmux.session_env(session, "PDO_ATTEMPT")
    }

    fn alive(&self, session: &str) -> bool {
        self.tmux.list_pdo_sessions().contains(session)
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::process::Command::new("tmux")
            .args(["-L", self.tmux.socket(), "kill-server"])
            .output();
        remove_socket_file(self.tmux.socket());
    }
}

/// Remove the socket file of `socket` under `${TMUX_TMPDIR:-/tmp}/tmux-*/`:
/// `kill-server` stops the server but leaves the file. The name is this
/// test's own (it embeds the test's pid), so no other server's is touched.
fn remove_socket_file(socket: &str) {
    let tmux_tmp = std::env::var_os("TMUX_TMPDIR")
        .filter(|dir| !dir.is_empty())
        .unwrap_or_else(|| "/tmp".into());
    for dir in std::fs::read_dir(tmux_tmp).into_iter().flatten().flatten() {
        if dir.file_name().to_string_lossy().starts_with("tmux-") {
            let _ = std::fs::remove_file(dir.path().join(socket));
        }
    }
}

fn wait_for_file(path: &Path) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(text) = std::fs::read_to_string(path) {
            if !text.is_empty() {
                return text;
            }
        }
        assert!(
            Instant::now() < deadline,
            "{} never written",
            path.display()
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_tentative_session_carries_its_attempt_and_its_process_sees_it() {
    let bench = Bench::new("carries");
    let session = bench.launch(RUN, "n", 1, 3).unwrap();
    assert_eq!(bench.attempt_of(&session).as_deref(), Some("3"));
    assert_eq!(wait_for_file(&bench.seen("n", 1, 3)), "3\n");
}

/// CORE-776: gone before its process does anything, whatever becomes of the
/// daemon that launched it.
#[test]
fn a_session_deletes_the_mark_that_says_it_never_opened() {
    let bench = Bench::new("unopened");
    let mark = bench.unopened(&node_session_name(RUN, "n", 1));
    std::fs::write(&mark, "").unwrap();
    bench.launch(RUN, "n", 1, 1).unwrap();
    wait_for_file(&bench.seen("n", 1, 1));
    assert!(!mark.exists());
}

#[test]
fn a_new_attempt_of_the_iteration_stops_the_live_session_of_the_earlier_one() {
    let bench = Bench::new("same-iter");
    let session = bench.launch(RUN, "n", 1, 1).unwrap();
    wait_for_file(&bench.seen("n", 1, 1));

    // A Retry in a bounded loop: the same iteration, the next attempt.
    assert_eq!(bench.launch(RUN, "n", 1, 2).unwrap(), session);

    assert_eq!(bench.attempt_of(&session).as_deref(), Some("2"));
    assert_eq!(wait_for_file(&bench.seen("n", 1, 2)), "2\n");
}

#[test]
fn the_next_iteration_stops_the_live_session_of_the_previous_one() {
    let bench = Bench::new("next-iter");
    let first = bench.launch(RUN, "n", 1, 1).unwrap();
    // A Retry outside a loop: the next iteration, a session of its own name.
    let second = bench.launch(RUN, "n", 2, 1).unwrap();

    assert!(!bench.alive(&first), "the orphan is stopped");
    assert!(bench.alive(&second));
    assert_eq!(bench.attempt_of(&second).as_deref(), Some("1"));
}

#[test]
fn a_session_carrying_no_attempt_counts_as_earlier() {
    let bench = Bench::new("unmarked");
    // Launched before sessions carried their attempt.
    let session = node_session_name(RUN, "n", 1);
    bench
        .tmux
        .new_session(&session, bench.dir.path(), "sleep 60", None)
        .unwrap();

    bench.launch(RUN, "n", 1, 2).unwrap();

    assert_eq!(bench.attempt_of(&session).as_deref(), Some("2"));
    assert_eq!(wait_for_file(&bench.seen("n", 1, 2)), "2\n");
}

#[test]
fn a_second_launch_of_the_same_tentative_stays_a_benign_no_op() {
    let bench = Bench::new("same");
    let session = bench.launch(RUN, "n", 1, 1).unwrap();
    wait_for_file(&bench.seen("n", 1, 1));

    assert!(matches!(
        bench.launch(RUN, "n", 1, 1),
        Err(LaunchError::AlreadyLaunched { .. })
    ));

    assert!(bench.alive(&session));
    assert_eq!(bench.attempt_of(&session).as_deref(), Some("1"));
}

#[test]
fn a_late_launch_of_an_earlier_attempt_never_stops_the_later_one() {
    let bench = Bench::new("late");
    let session = bench.launch(RUN, "n", 1, 2).unwrap();

    assert!(matches!(
        bench.launch(RUN, "n", 1, 1),
        Err(LaunchError::AlreadyLaunched { .. })
    ));

    assert!(bench.alive(&session));
    assert_eq!(bench.attempt_of(&session).as_deref(), Some("2"));
}

#[test]
fn the_sessions_of_another_node_or_another_run_are_never_touched() {
    let bench = Bench::new("others");
    let other_node = bench.launch(RUN, "m", 1, 1).unwrap();
    // A node whose id starts like this one's.
    let longer_id = bench.launch(RUN, "n-x", 1, 1).unwrap();
    let other_run = bench.launch("20261209-000000-abc0002", "n", 1, 1).unwrap();
    // Launched before sessions carried their attempt, of another node.
    let unmarked = node_session_name(RUN, "k", 1);
    bench
        .tmux
        .new_session(&unmarked, bench.dir.path(), "sleep 60", None)
        .unwrap();

    bench.launch(RUN, "n", 3, 2).unwrap();

    for session in [&other_node, &longer_id, &other_run, &unmarked] {
        assert!(bench.alive(session), "{session} untouched");
    }
}

#[test]
fn a_late_launch_of_an_earlier_iteration_never_brings_its_session_back() {
    let bench = Bench::new("late-iter");
    let earlier = node_session_name(RUN, "n", 1);
    let later = bench.launch(RUN, "n", 2, 1).unwrap();

    // A launch of iteration 1, replayed after iteration 2 was launched.
    assert!(matches!(
        bench.launch(RUN, "n", 1, 1),
        Err(LaunchError::AlreadyLaunched { .. })
    ));

    assert!(!bench.alive(&earlier), "no orphan born again");
    assert!(bench.alive(&later));
}

#[test]
fn the_laps_of_a_collection_run_side_by_side_and_only_a_new_attempt_of_one_stops_it() {
    let bench = Bench::new("laps");
    let side = Iterations::SideBySide;
    let first = bench.launch_with(RUN, "n", 1, 1, side).unwrap();
    // The second lap starts while the first runs: neither is earlier.
    let second = bench.launch_with(RUN, "n", 2, 1, side).unwrap();
    assert!(bench.alive(&first), "a sibling lap is never stopped");
    assert!(bench.alive(&second));

    // A Retry of the first lap: its next attempt, a later lap running.
    bench.launch_with(RUN, "n", 1, 2, side).unwrap();
    assert_eq!(bench.attempt_of(&first).as_deref(), Some("2"));
    assert!(
        bench.alive(&second),
        "a new attempt of one lap leaves the others"
    );
    assert_eq!(bench.attempt_of(&second).as_deref(), Some("1"));
}

/// The tail of a resumed session: it writes the attempt it was exported
/// where `bench` reads it for `(node, iter)`, then waits.
fn resumed_tail(dir: &Path, node: &str, iter: i64) -> String {
    let seen = dir.join(format!("{node}-{iter}-resumed.seen"));
    format!("echo \"$PDO_ATTEMPT\" > '{}'; sleep 60", seen.display())
}

#[test]
fn a_relaunch_resumed_as_a_new_tentative_stops_the_session_of_the_earlier_one() {
    let dir = tempfile::tempdir().unwrap();
    let bench = Bench::with_tail("resume-new", Some(resumed_tail(dir.path(), "n", 1)));
    // Attempt 1 still runs: its Runner was only presumed lost.
    let session = bench.launch(RUN, "n", 1, 1).unwrap();
    wait_for_file(&bench.seen("n", 1, 1));

    // « Relaunch node » resumes the conversation as attempt 2, on this Runner.
    assert_eq!(bench.resume("n", 1, 2).unwrap(), session);

    assert_eq!(bench.attempt_of(&session).as_deref(), Some("2"));
    assert_eq!(
        wait_for_file(&dir.path().join("n-1-resumed.seen")),
        "2\n",
        "the session is the resumed one, never the earlier Tentative's"
    );
}

/// What a Runner declares at the opening of a link (CORE-502): each node
/// session alive there with the attempt it carries, none for a session
/// launched before sessions carried it; never a session of no node.
#[test]
fn a_runner_declares_its_live_node_sessions_with_their_tentative() {
    let bench = Bench::new("declares");
    let marked = bench.launch(RUN, "n", 2, 3).unwrap();
    let unmarked = node_session_name(RUN, "k", 1);
    bench
        .tmux
        .new_session(&unmarked, bench.dir.path(), "sleep 60", None)
        .unwrap();
    let manager = pdo_session::domain::names::manager_session_name(RUN);
    bench
        .tmux
        .new_session(&manager, bench.dir.path(), "sleep 60", None)
        .unwrap();

    let declared = bench.runner.declare_sessions();

    let found: Vec<(String, String, i64, Option<u32>)> = declared
        .into_iter()
        .map(|d| {
            assert_eq!(d.run_id, RUN);
            (d.session, d.node_id, d.iter, d.attempt)
        })
        .collect();
    assert_eq!(
        found,
        vec![
            (unmarked, "k".to_string(), 1, None),
            (marked, "n".to_string(), 2, Some(3)),
        ]
    );
}

#[test]
fn a_late_resume_of_an_earlier_attempt_never_stops_the_later_one() {
    let dir = tempfile::tempdir().unwrap();
    let bench = Bench::with_tail("resume-late", Some(resumed_tail(dir.path(), "n", 1)));
    let session = bench.launch(RUN, "n", 1, 2).unwrap();
    wait_for_file(&bench.seen("n", 1, 2));

    assert!(bench.resume("n", 1, 1).is_err());

    assert!(bench.alive(&session));
    assert_eq!(bench.attempt_of(&session).as_deref(), Some("2"));
}

#[test]
fn a_resume_leaves_the_other_iterations_and_nodes_of_the_run() {
    let dir = tempfile::tempdir().unwrap();
    let bench = Bench::with_tail("resume-others", Some(resumed_tail(dir.path(), "n", 2)));
    let lap = bench
        .launch_with(RUN, "n", 1, 1, Iterations::SideBySide)
        .unwrap();
    let other_node = bench.launch(RUN, "m", 2, 1).unwrap();

    bench.resume("n", 2, 2).unwrap();

    assert!(bench.alive(&lap), "another iteration of the node is left");
    assert!(bench.alive(&other_node));
    assert_eq!(wait_for_file(&dir.path().join("n-2-resumed.seen")), "2\n");
}

#[test]
fn a_declared_session_is_stopped_only_while_it_runs_the_declared_tentative() {
    let bench = Bench::new("stopdecl");
    let session = bench.launch(RUN, "n", 1, 2).unwrap();
    // Declared with attempt 1, it now runs attempt 2 under the same name.
    assert!(!bench.runner.runs_declared(&session, Some(1)));
    assert!(!bench.runner.runs_declared(&session, None));
    assert!(bench.runner.runs_declared(&session, Some(2)));
    bench.tmux.kill(&session);
    assert!(!bench.runner.runs_declared(&session, Some(2)), "gone");
}
