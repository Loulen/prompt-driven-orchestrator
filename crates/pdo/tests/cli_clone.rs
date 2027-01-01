//! Layer 3a — `pdo project member add <id> <URL>` through the real binary,
//! against a real daemon: the clone, its reuse, its refusals and failures,
//! Ctrl+C. The routes it calls: `routes_clones.rs`; a path: `cli_operator.rs`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, Command, ExitStatus, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;

use crate::cli_operator::{pdo, pdo_in};
use crate::common::flow;
use crate::common::TestDaemon;
use crate::routes_clones::{origin, set_clones_folder};

/// A daemon, its clones folder, an origin to clone and a Projet to fill.
struct Bench {
    daemon: TestDaemon,
    clones: tempfile::TempDir,
    source: tempfile::TempDir,
    project: String,
}

impl Bench {
    async fn new() -> Self {
        let daemon = TestDaemon::spawn(flow::git_init).await.unwrap();
        let clones = tempfile::tempdir().unwrap();
        set_clones_folder(&daemon, clones.path().to_str().unwrap()).await;
        let created = pdo(&daemon, &["project", "create", "Web", "--json"]).await;
        let project = created.json()["id"].as_str().unwrap().to_string();
        Self {
            daemon,
            clones,
            source: tempfile::tempdir().unwrap(),
            project,
        }
    }

    async fn add(&self, url: &str) -> crate::cli_operator::Out {
        pdo(
            &self.daemon,
            &["project", "member", "add", &self.project, url],
        )
        .await
    }

    async fn members(&self) -> serde_json::Value {
        self.daemon
            .get_json(&format!("/projects/{}", self.project))
            .await["members"]
            .clone()
    }

    /// Everything the clones folder holds, hidden leftovers included.
    fn cloned(&self) -> Vec<String> {
        std::fs::read_dir(self.clones.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect()
    }
}

#[tokio::test]
async fn a_url_is_cloned_added_then_reused() {
    let bench = Bench::new().await;
    let url = origin(&bench.source.path().join("analytics"));
    let clone = bench.clones.path().join("analytics");
    let path = clone.display().to_string();

    let added = bench.add(&url).await;
    assert_eq!(added.ok(), format!("{path} added: {path}\n"));
    assert!(
        added.stderr.contains(&format!("Cloning {url} into {path}")),
        "{}",
        added.stderr
    );
    assert_eq!(bench.members().await, json!([path]));
    assert_eq!(
        flow::git(&clone, &["rev-list", "--count", "HEAD"]).trim(),
        "2"
    );

    // Again: the clone is reused, one member still.
    std::fs::write(clone.join("marker"), "kept").unwrap();
    let again = bench.add(&url).await;
    assert_eq!(again.ok(), format!("{path} added: {path}\n"));
    assert!(
        again
            .stderr
            .contains(&format!("Already cloned in {path}: reused")),
        "{}",
        again.stderr
    );
    assert!(!again.stderr.contains("Cloning"), "{}", again.stderr);
    assert!(clone.join("marker").exists());
    assert_eq!(bench.members().await, json!([path]));
}

#[tokio::test]
async fn json_prints_the_project_alone_as_for_a_path() {
    let bench = Bench::new().await;
    let url = origin(&bench.source.path().join("app"));
    let args = ["project", "member", "add", &bench.project, &url, "--json"];
    let by_url = pdo(&bench.daemon, &args).await;
    assert!(by_url.stderr.contains("Cloning"), "{}", by_url.stderr);
    let by_url = by_url.json();
    let path = bench.clones.path().join("app").display().to_string();
    assert_eq!(by_url["members"], json!([path]));

    // A path still is one, relative to the working directory.
    let args = ["project", "member", "add", &bench.project, "app", "--json"];
    let by_path = pdo_in(&bench.daemon.url(), bench.clones.path(), &args).await;
    assert_eq!(by_path.json(), by_url);
}

#[tokio::test]
async fn a_refused_or_failed_clone_says_why_and_adds_nothing() {
    let bench = Bench::new().await;

    let absent = bench.add("file:///definitely/not/a/repo.git").await;
    assert_eq!(absent.code, Some(1), "{}", absent.stderr);
    assert!(
        absent
            .stderr
            .contains("No repository answers at file:///definitely/not/a/repo.git: fatal: "),
        "{}",
        absent.stderr
    );
    assert!(bench.cloned().is_empty(), "{:?}", bench.cloned());

    // No scheme git clones: refused as a URL, the token it holds left out.
    let scheme = bench.add("ftp://me:s3cret@host/x").await;
    assert_eq!(scheme.code, Some(1), "{}", scheme.stderr);
    assert!(
        scheme.stderr.contains("not a repository URL: ftp://host/x"),
        "{}",
        scheme.stderr
    );
    assert!(!scheme.stderr.contains("folder"), "{}", scheme.stderr);

    // An unknown Projet, or none (an empty variable of a script).
    let url = origin(&bench.source.path().join("busy"));
    for project in ["no-such-project", ""] {
        let unknown = pdo(&bench.daemon, &["project", "member", "add", project, &url]).await;
        assert_eq!(unknown.code, Some(4), "{}", unknown.stderr);
        assert!(
            unknown.stderr.contains("no such project"),
            "{}",
            unknown.stderr
        );
        assert!(bench.cloned().is_empty(), "{:?}", bench.cloned());
    }

    // The folder of that name holds something else: left as it is.
    let busy = bench.clones.path().join("busy");
    std::fs::create_dir(&busy).unwrap();
    std::fs::write(busy.join("file"), "x").unwrap();
    let taken = bench.add(&url).await;
    assert_eq!(taken.code, Some(1), "{}", taken.stderr);
    assert!(
        taken
            .stderr
            .contains("already exists and is not a clone of"),
        "{}",
        taken.stderr
    );
    assert_eq!(std::fs::read_to_string(busy.join("file")).unwrap(), "x");
    assert!(!busy.join(".git").exists());
    assert_eq!(bench.members().await, json!([]));
}

#[tokio::test]
async fn a_signal_cancels_the_clone_and_leaves_nothing() {
    let bench = Bench::new().await;
    let host = ClosedHost::new(bench.source.path());
    for signal in [libc::SIGINT, libc::SIGTERM] {
        let adding = Adding::started(&bench, &host.url("me:s3cret@", "slow.git")).await;
        adding.signal(signal);
        let (status, stdout, stderr) = adding.ended().await;
        assert_eq!(status.signal(), Some(signal), "{status:?} {stderr}");
        assert!(
            stderr.contains("Clone cancelled: nothing was kept, nothing was added"),
            "{stderr}"
        );
        assert!(!stderr.contains("s3cret"), "{stderr}");
        assert_eq!(stdout, "");
        assert!(bench.cloned().is_empty(), "{:?}", bench.cloned());
        let jobs = bench.daemon.get_json("/repos/clones").await;
        assert_eq!(jobs[0]["state"], "cancelled", "{jobs}");
        assert_eq!(bench.members().await, json!([]));
        host.assert_no_git_left().await;
    }
}

#[tokio::test]
async fn a_clone_whose_project_is_deleted_says_it_joined_none() {
    let bench = Bench::new().await;
    let bare = bench.source.path().join("slow.git");
    origin(&bench.source.path().join("origin"));
    flow::git(
        bench.source.path(),
        &["clone", "--bare", "origin", "slow.git"],
    );
    flow::git(&bare, &["update-server-info"]);
    let host = ClosedHost::new(bench.source.path());

    let adding = Adding::started(&bench, &host.url("", "slow.git")).await;
    pdo(&bench.daemon, &["project", "delete", &bench.project])
        .await
        .ok();
    host.open();
    let (status, stdout, stderr) = adding.ended().await;
    assert_eq!(status.code(), Some(1), "{stderr}");
    let path = bench.clones.path().join("slow");
    assert!(
        stderr.contains(&format!(
            "the clone is in {}, but it joined no Project",
            path.display()
        )),
        "{stderr}"
    );
    assert_eq!(stdout, "");
    assert!(path.join(".git").is_dir(), "the clone is there");
}

/// A Git host over HTTP that answers nothing until it is opened, then the
/// files of a folder (git's « dumb » protocol).
struct ClosedHost {
    port: u16,
    gate: Arc<(Mutex<bool>, Condvar)>,
}

impl ClosedHost {
    fn new(root: &Path) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let (root, opened) = (root.to_path_buf(), gate.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (root, opened) = (root.clone(), opened.clone());
                std::thread::spawn(move || {
                    let (open, changed) = &*opened;
                    drop(
                        changed
                            .wait_while(open.lock().unwrap(), |open| !*open)
                            .unwrap(),
                    );
                    let _ = serve_file(stream, &root);
                });
            }
        });
        Self { port, gate }
    }

    fn url(&self, credentials: &str, repository: &str) -> String {
        format!("http://{credentials}127.0.0.1:{}/{repository}", self.port)
    }

    /// git's helpers wait for this host no more: a killed one may take a
    /// moment to go.
    async fn assert_no_git_left(&self) {
        let named = format!("127.0.0.1:{}/", self.port);
        let since = Instant::now();
        loop {
            let args = ["-A", "-ww", "-o", "args="];
            let out = Command::new("ps").args(args).output().unwrap();
            let out = String::from_utf8_lossy(&out.stdout).into_owned();
            let Some(left) = out.lines().find(|line| line.contains(&named)) else {
                break;
            };
            assert!(since.elapsed() < Duration::from_secs(10), "left: {left}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    fn open(&self) {
        *self.gate.0.lock().unwrap() = true;
        self.gate.1.notify_all();
    }
}

fn serve_file(mut stream: TcpStream, root: &Path) -> std::io::Result<()> {
    let mut lines = BufReader::new(stream.try_clone()?).lines();
    let request = lines.next().transpose()?.unwrap_or_default();
    while lines.next().transpose()?.is_some_and(|l| !l.is_empty()) {}
    let target = request.split(' ').nth(1).unwrap_or("/");
    let file = target.split('?').next().unwrap_or("/");
    let (status, body) = match std::fs::read(root.join(file.trim_start_matches('/'))) {
        Ok(body) => ("200 OK", body),
        Err(_) => ("404 Not Found", Vec::new()),
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(&body)
}

/// `pdo project member add` while it runs.
struct Adding {
    child: Child,
    stderr: BufReader<ChildStderr>,
    said: String,
}

impl Adding {
    /// Started, once it says that the daemon clones.
    async fn started(bench: &Bench, url: &str) -> Self {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_pdo"));
        cmd.args(["project", "member", "add", &bench.project, url])
            .current_dir::<PathBuf>(bench.daemon.repo_root().into())
            .env("PDO_DAEMON_URL", bench.daemon.url())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // SAFETY: async-signal-safe. A test run in the background of a script
        // inherits SIGINT ignored, and would hand it on.
        unsafe {
            cmd.pre_exec(|| {
                libc::signal(libc::SIGINT, libc::SIG_DFL);
                Ok(())
            });
        }
        tokio::task::spawn_blocking(move || {
            let mut child = cmd.spawn().unwrap();
            let mut stderr = BufReader::new(child.stderr.take().unwrap());
            let mut said = String::new();
            while !said.contains("Cloning") {
                let read = stderr.read_line(&mut said).unwrap();
                assert_ne!(read, 0, "ended before it cloned: {said}");
            }
            Self {
                child,
                stderr,
                said,
            }
        })
        .await
        .unwrap()
    }

    fn signal(&self, signal: libc::c_int) {
        // SAFETY: a plain system call on a child not waited for yet.
        assert_eq!(unsafe { libc::kill(self.child.id() as i32, signal) }, 0);
    }

    /// How it ended, its standard output and its standard error.
    async fn ended(mut self) -> (ExitStatus, String, String) {
        tokio::task::spawn_blocking(move || {
            self.stderr.read_to_string(&mut self.said).unwrap();
            let out = self.child.wait_with_output().unwrap();
            let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
            (out.status, stdout, self.said)
        })
        .await
        .unwrap()
    }
}
