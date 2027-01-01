//! A Run back on a Runner that still tidies its earlier stay (CORE-745).

use super::*;
use crate::adapters::runner_mode as mode;

/// A Runner serving under `root`, told what a daemon tells it; what it
/// answers.
struct Serving {
    inbound: Arc<dyn pdo_extension_api::FrameSink>,
    replies: Replies,
    stop: tokio::sync::oneshot::Sender<()>,
    serving: tokio::task::JoinHandle<anyhow::Result<()>>,
}

type Replies = Arc<Mutex<std::collections::HashMap<u64, crate::domain::contract::Reply>>>;

struct Kept(Replies);

impl pdo_extension_api::FrameLink for Kept {
    fn send(
        &self,
        frame: pdo_extension_api::RunnerFrame,
    ) -> Result<(), pdo_extension_api::LinkDown> {
        use crate::domain::contract::FromRunner;
        if let Ok(FromRunner::Reply { id, reply }) =
            crate::domain::contract::wire::from_frame(frame)
        {
            self.0.lock().unwrap().insert(id, reply);
        }
        Ok(())
    }
}

impl Serving {
    async fn under(root: &std::path::Path) -> Self {
        let args = vec!["--root".into(), root.to_string_lossy().into_owned()];
        let args = pdo_extension_api::RunnerModeArgs::new(args);
        let options = mode::RunnerModeOptions::from_args(&args).unwrap();
        let slot: Arc<Mutex<Option<Arc<dyn pdo_extension_api::FrameSink>>>> = Arc::default();
        let replies = Replies::default();
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let (given, link) = (slot.clone(), replies.clone());
        let serving = tokio::spawn(mode::serve_until(
            options,
            move |inbound: Arc<dyn pdo_extension_api::FrameSink>, _| {
                *given.lock().unwrap() = Some(inbound);
                Some(Box::new(Kept(link.clone())) as Box<dyn pdo_extension_api::FrameLink>)
            },
            async {
                let _ = stopped.await;
            },
        ));
        until("the link opens", || slot.lock().unwrap().is_some()).await;
        let inbound = slot.lock().unwrap().clone().unwrap();
        Self {
            inbound,
            replies,
            stop,
            serving,
        }
    }

    fn ask(&self, id: u64, request: RunnerRequest) {
        let request = Box::new(request);
        let message = crate::domain::contract::ToRunner::Request { id, request };
        self.inbound
            .frame(crate::domain::contract::wire::to_frame(&message));
    }

    /// Request `id`, answered without an error.
    async fn answered(&self, id: u64) {
        until("the request is answered", || {
            self.replies.lock().unwrap().contains_key(&id)
        })
        .await;
        let reply = self.replies.lock().unwrap()[&id].clone();
        assert!(
            !matches!(reply, crate::domain::contract::Reply::Err { .. }),
            "{reply:?}"
        );
    }

    async fn stopped(self) {
        self.stop.send(()).unwrap();
        let within = std::time::Duration::from_secs(30);
        let served = tokio::time::timeout(within, self.serving).await;
        served.expect("stopped").unwrap().unwrap();
    }
}

async fn until(what: &str, mut seen: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !seen() {
        assert!(std::time::Instant::now() < deadline, "never: {what}");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

/// A process in `dir` that takes a second to end once told to, `told` made as
/// it is.
async fn slow_to_end(dir: &std::path::Path, told: &std::path::Path) {
    let ready = told.with_extension("ready");
    let script = "trap 'touch \"$1\"; exec sleep 1' TERM; touch \"$2\"; \
                  while :; do sleep 0.05; done";
    std::process::Command::new("setsid")
        .args(["-f", "bash", "-c", script, "bash"])
        .args([told, &ready])
        .current_dir(dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    until("the process runs", || ready.exists()).await;
}

/// A repository with the branch of `runs`; its address.
fn origin(dir: &std::path::Path, runs: &[&str]) -> String {
    let git = |args: &[&str]| {
        let me = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
        let args: Vec<&str> = me.iter().chain(args).copied().collect();
        crate::adapters::files::git(dir, &args, &[]).unwrap()
    };
    git(&["init", "--quiet"]);
    git(&["commit", "--quiet", "--allow-empty", "-m", "first"]);
    for run in runs {
        git(&["branch", &format!("pdo/run-{run}")]);
    }
    dir.to_string_lossy().into_owned()
}

/// What the daemon asks of the Runner `run` comes back on.
fn back(run: &str, url: &str) -> RunnerRequest {
    RunnerRequest::PrepareRun(crate::domain::contract::PrepareRun {
        run_id: run.into(),
        clone_url: Some(url.into()),
        branch: format!("pdo/run-{run}"),
        fork_sha: None,
        git_env: Vec::new(),
        identity: Default::default(),
        reset_to: None,
        keep_folder: false,
    })
}

/// Set aside, resumed elsewhere, then back here within seconds: a Run whose
/// earlier stay a list said gone is not tidied by it once it is back, whether
/// the list had not reached it yet or was tidying it. Nothing of its earlier
/// stay is left in its new clone.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_back_while_its_earlier_stay_is_tidied_keeps_its_new_clone() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root");
    let repository = dir.path().join("origin");
    std::fs::create_dir_all(&repository).unwrap();
    // In the order they are tidied.
    let (first, second) = ("r-1", "r-2");
    let url = origin(&repository, &[first, second]);
    let runner = Serving::under(&root).await;
    let worktree = |run: &str| {
        pdo_workspace::domain::worktree_layout::worktree_dir_for_run(&root.join(run), run)
    };
    for (id, run) in [(1, first), (2, second)] {
        runner.ask(id, back(run, &url));
        runner.answered(id).await;
        std::fs::write(root.join(run).join(".pdo/earlier"), "stay").unwrap();
    }
    let told = dir.path().join("told");
    slow_to_end(&root.join(first), &told).await;

    // They left: the first one takes a second to be tidied.
    runner.ask(3, RunnerRequest::EntrustedRuns { runs: vec![] });
    until("the first one is being tidied", || told.exists()).await;
    for (id, run) in [(4, second), (5, first)] {
        runner.ask(id, back(run, &url));
    }
    for (id, run) in [(4, second), (5, first)] {
        runner.answered(id).await;
        std::fs::write(worktree(run).join("notes.txt"), "not committed").unwrap();
    }

    // Lists are applied one at a time: once the next one tidied `r-3`, the
    // first one is over.
    std::fs::create_dir_all(root.join("r-3/.git")).unwrap();
    let live = [first, second].map(EntrustedRun::live).to_vec();
    runner.ask(6, RunnerRequest::EntrustedRuns { runs: live });
    until("the next list is applied", || !root.join("r-3").exists()).await;
    for run in [first, second] {
        assert!(worktree(run).join("notes.txt").exists(), "{run}: its work");
        let earlier = root.join(run).join(".pdo/earlier");
        assert!(!earlier.exists(), "{run}: its earlier stay");
    }
    runner.stopped().await;
}
