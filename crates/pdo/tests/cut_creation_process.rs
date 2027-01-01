//! A real `pdo daemon` stopped by SIGKILL or SIGTERM around the opening of the
//! first session of a Run (CORE-776), then started again on the same port, so
//! on the same tmux socket.
//!
//! - `node_started` written, the session not open yet: the next daemon starts
//!   the node, one agent in all;
//! - the session open: the next daemon starts nothing, whether it lives on or
//!   died meanwhile.
//!
//! A `tmux` in front of the real one holds the creation of the sessions while
//! the test asks for it, and gives up once its daemon is gone.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::common::ensure_pdo_on_path;
use crate::extension_installed::{free_port, real_daemon_on};
use crate::provided_runner::{seed, PIPELINE, YAML};

const LIMIT: Duration = Duration::from_secs(60);

struct Machine {
    root: tempfile::TempDir,
    home: tempfile::TempDir,
    port: u16,
    path: String,
    daemon: Option<std::process::Child>,
    url: String,
}

impl Machine {
    /// Its first node waits for the file `go` of the home before it ends.
    async fn start() -> Self {
        ensure_pdo_on_path();
        let (root, home) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let body = |node: &str| {
            format!(
                "#!/usr/bin/env bash\nset -eu\necho {node} >> '{home}/agents'\n\
                 while [ -d '{home}' ] && [ ! -e '{home}/go' ]; do sleep 0.05; done\n\
                 echo done > \"$PDO_OUTPUT_OUT\"\n",
                home = home.path().display()
            )
        };
        seed(YAML, vec![("a", body("a")), ("b", body("b"))])(root.path()).unwrap();
        let path = std::env::var("PATH").unwrap();
        let path = format!("{}:{path}", holding_tmux(home.path(), &path).display());
        let mut machine = Self {
            root,
            home,
            port: free_port(),
            path,
            daemon: None,
            url: String::new(),
        };
        machine.boot().await;
        machine
    }

    async fn boot(&mut self) {
        let env = [
            ("HOME", self.home.path().to_str().unwrap()),
            ("PATH", self.path.as_str()),
            // The boot recovery runs, as on a daemon of its own.
            ("PDO_DAEMON_NO_CLEANUP", "0"),
        ];
        let (child, url) = real_daemon_on(self.port, self.root.path(), &env).await;
        (self.daemon, self.url) = (Some(child), url);
    }

    fn stop(&mut self, signal: i32) {
        let mut daemon = self.daemon.take().unwrap();
        // SAFETY: a signal to the child this test spawned.
        unsafe { libc::kill(daemon.id() as i32, signal) };
        daemon.wait().unwrap();
    }

    fn put(&self, file: &str) {
        std::fs::write(self.home.path().join(file), "").unwrap();
    }

    /// The agents that ran, in order.
    fn agents(&self) -> Vec<String> {
        let agents = std::fs::read_to_string(self.home.path().join("agents"));
        let agents = agents.unwrap_or_default();
        agents.lines().map(String::from).collect()
    }

    fn tmux(&self, args: &[&str]) {
        let _ = std::process::Command::new("tmux")
            .args(["-L", &format!("pdo-{}", self.port)])
            .args(args)
            .output();
    }

    /// Ask for a Run, whose creation may never answer, and wait until its log
    /// has a `node_started`: its id.
    async fn create(&self) -> String {
        let url = format!("{}/runs", self.url);
        let body = json!({
            "pipeline": PIPELINE,
            "input": "hello",
            "target_repo": self.root.path(),
        });
        tokio::spawn(async move { reqwest::Client::new().post(url).json(&body).send().await });
        let first = || async {
            let list = self.get("/runs").await;
            let runs = list["runs"].as_array().or(list.as_array());
            runs.and_then(|r| r.first()?["run_id"].as_str().map(String::from))
        };
        self.until("the Run to be created", || async {
            first().await.is_some()
        })
        .await;
        let run_id = first().await.unwrap();
        self.until("its first node to be reserved", || async {
            self.count(&run_id, "node_started").await == 1
        })
        .await;
        run_id
    }

    async fn get(&self, path: &str) -> Value {
        let answer = reqwest::get(format!("{}{path}", self.url)).await.unwrap();
        answer.json().await.unwrap()
    }

    async fn count(&self, run_id: &str, kind: &str) -> usize {
        let answer = self.get(&format!("/runs/{run_id}/events")).await;
        let events = answer["events"].as_array().or(answer.as_array()).unwrap();
        events.iter().filter(|e| e["kind"] == kind).count()
    }

    async fn status(&self, run_id: &str) -> Value {
        self.get(&format!("/runs/{run_id}")).await["status"].clone()
    }

    async fn until<F: std::future::Future<Output = bool>>(
        &self,
        what: &str,
        holds: impl Fn() -> F,
    ) {
        let deadline = Instant::now() + LIMIT;
        while !holds().await {
            assert!(Instant::now() < deadline, "never happened: {what}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        if let Some(mut daemon) = self.daemon.take() {
            let _ = daemon.kill();
            let _ = daemon.wait();
        }
        self.tmux(&["kill-server"]);
    }
}

/// The folder of a `tmux` whose `new-session` waits while `hold` exists in
/// `home`, and makes nothing once the daemon that asked is gone.
fn holding_tmux(home: &Path, path: &str) -> std::path::PathBuf {
    let real = std::env::split_paths(path)
        .map(|dir| dir.join("tmux"))
        .find(|tmux| tmux.is_file())
        .expect("tmux is on the PATH");
    let dir = home.join("bin");
    std::fs::create_dir_all(&dir).unwrap();
    let script = format!(
        "#!/usr/bin/env bash\n\
         case \" $* \" in *' new-session '*)\n\
         if [ -e '{home}/hold' ]; then\n\
           touch '{home}/reached'\n\
           while [ -e '{home}/hold' ]; do kill -0 \"$PPID\" 2>/dev/null || exit 1; sleep 0.02; done\n\
           kill -0 \"$PPID\" 2>/dev/null || exit 1\n\
         fi ;;\n\
         esac\n\
         exec '{real}' \"$@\"\n",
        home = home.display(),
        real = real.display()
    );
    std::fs::write(dir.join("tmux"), script).unwrap();
    std::fs::set_permissions(dir.join("tmux"), std::fs::Permissions::from_mode(0o755)).unwrap();
    dir
}

#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_stopped_before_the_first_session_opened_starts_it_once_back() {
    for signal in [libc::SIGKILL, libc::SIGTERM] {
        let mut machine = Machine::start().await;
        machine.put("hold");
        machine.put("go");
        let run_id = machine.create().await;
        let reached = machine.home.path().join("reached");
        machine
            .until("tmux to be asked for it", || async { reached.exists() })
            .await;
        machine.stop(signal);
        std::fs::remove_file(machine.home.path().join("hold")).unwrap();
        assert!(machine.agents().is_empty(), "no agent left");

        machine.boot().await;
        machine
            .until("the Run to complete", || async {
                machine.status(&run_id).await == "completed"
            })
            .await;
        assert_eq!(machine.agents(), ["a", "b"], "one agent for each node");
        assert_eq!(machine.count(&run_id, "node_interrupted").await, 0);
        // The start no session followed, given back.
        assert_eq!(machine.count(&run_id, "node_invalidated").await, 1);
        assert_eq!(machine.count(&run_id, "node_started").await, 3);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_stopped_once_the_first_session_opened_starts_nothing_again() {
    let mut machine = Machine::start().await;
    let run_id = machine.create().await;
    machine
        .until("the first agent", || async { machine.agents() == ["a"] })
        .await;

    // It lives on: the next daemon finds it at work.
    machine.stop(libc::SIGKILL);
    machine.boot().await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(machine.status(&run_id).await, "running");
    assert_eq!(machine.count(&run_id, "node_started").await, 1);

    // It died with the machine: interrupted, for its user to decide.
    machine.stop(libc::SIGKILL);
    machine.tmux(&["kill-server"]);
    machine.boot().await;
    machine
        .until("the Run to wait for its user", || async {
            machine.status(&run_id).await == "awaiting_user"
        })
        .await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(machine.count(&run_id, "node_started").await, 1);
    assert_eq!(machine.count(&run_id, "node_interrupted").await, 1);
    assert_eq!(machine.agents(), ["a"]);
}
