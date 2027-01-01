//! The Ménage de fin de Run of `pdo runner` (ADR-0136).

use std::sync::Mutex;

use super::*;
use crate::domain::contract::SecretOp;

#[test]
fn a_workspace_is_a_clone_or_a_runs_layout_never_a_hidden_or_stray_directory() {
    let root = tempfile::tempdir().unwrap();
    let clone = root.path().join("r1");
    std::fs::create_dir_all(clone.join(".git")).unwrap();
    let layout = root.path().join("r2");
    std::fs::create_dir_all(pdo_workspace::domain::worktree_layout::default_run_dir(
        &layout, "r2",
    ))
    .unwrap();
    let stray = root.path().join("notes");
    std::fs::create_dir_all(&stray).unwrap();
    let hidden = root.path().join(".reference");
    std::fs::create_dir_all(hidden.join(".git")).unwrap();
    assert!(is_workspace(&clone, "r1"));
    assert!(is_workspace(&layout, "r2"));
    assert!(!is_workspace(&stray, "notes"));
    assert!(!is_workspace(&hidden, ".reference"));
}

#[test]
fn a_list_spares_a_run_launched_after_it_never_one_launched_before() {
    let entrusting = Entrusting::default();
    let launch = |run: &str| {
        RunnerRequest::ResumeNode(crate::domain::contract::ResumeCommand {
            key: crate::domain::contract::AttemptKey::new(run, "w", 1, 1),
            session: "s".into(),
            working_dir: "/w".into(),
            harness: Box::new(pdo_harness::registry::claude()),
            effort: None,
            session_id: None,
            sandbox: None,
            turn_end_hook: false,
            interactive: false,
            session_env: vec![],
            message: None,
            model: None,
            hosted: None,
        })
    };
    entrusting.touch(&launch("before"));
    let first = entrusting.arrived(&[], vec![]);
    entrusting.touch(&launch("after"));
    assert!(!entrusting.spares("before", first));
    assert!(entrusting.spares("after", first));
    assert!(!entrusting.spares("never", first));
    let second = entrusting.arrived(&[], vec![]);
    assert!(
        !entrusting.spares("after", second),
        "the next list names it"
    );
    entrusting.touch(&RunnerRequest::ResendUnacknowledged);
}

#[test]
fn a_secret_given_after_a_list_is_spared_by_it_and_asking_the_names_changes_nothing() {
    let entrusting = Entrusting::default();
    let asked = |run: &str, op| RunnerRequest::Secrets {
        run_id: run.into(),
        op,
    };
    let list = entrusting.arrived(&[], vec![]);
    entrusting.touch(&asked("asked", SecretOp::Names));
    let put = SecretOp::Put {
        name: "DEMO".into(),
        value: crate::domain::contract::SecretValue::new("a value"),
    };
    entrusting.touch(&asked("given", put));
    assert!(entrusting.spares("given", list));
    assert!(!entrusting.spares("asked", list));
}

/// A Run that launches after the list, before its tidy began, is not tidied;
/// one whose tidy began waits for its end.
#[test]
fn a_launch_spares_its_run_until_its_tidy_begins_then_waits_for_its_end() {
    let entrusting = Entrusting::default();
    let put = |run: &str| RunnerRequest::Secrets {
        run_id: run.into(),
        op: SecretOp::Put {
            name: "DEMO".into(),
            value: crate::domain::contract::SecretValue::new("a value"),
        },
    };
    let list = entrusting.arrived(&[], vec!["back".into(), "gone".into()]);
    entrusting.touch(&put("back"));
    assert!(entrusting.take_for("back", list, RunTidy::Gone).is_none());
    assert!(entrusting.no_longer_left("back"));

    let tidying = entrusting.take_for("gone", list, RunTidy::Gone).unwrap();
    entrusting.touch(&put("gone"));
    let over = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|threads| {
        let launch = threads.spawn(|| {
            let _in_hand = entrusting.take("gone");
            assert!(over.load(std::sync::atomic::Ordering::SeqCst));
        });
        std::thread::sleep(std::time::Duration::from_millis(100));
        over.store(true, std::sync::atomic::Ordering::SeqCst);
        drop(tidying);
        launch.join().unwrap();
    });
    // Touched while its tidy ran: the same list never tidies it again.
    assert!(entrusting.take_for("gone", list, RunTidy::Gone).is_none());
    assert!(!entrusting.no_longer_left("gone"), "tidied");
}

#[cfg(target_os = "linux")]
mod back;

struct Mute;

impl pdo_extension_api::FrameLink for Mute {
    fn send(
        &self,
        _frame: pdo_extension_api::RunnerFrame,
    ) -> Result<(), pdo_extension_api::LinkDown> {
        Ok(())
    }
}

/// A process named `tag` detached in `dir` (its parent exits at once): its
/// pid.
#[cfg(target_os = "linux")]
fn detached(dir: &std::path::Path, tag: &str) -> u32 {
    let out = std::process::Command::new("bash")
        .args([
            "-c",
            &format!("setsid bash -c 'exec -a {tag} sleep 600' >/dev/null 2>&1 & echo $!"),
        ])
        .current_dir(dir)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse().unwrap()
}

#[cfg(target_os = "linux")]
fn alive(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| {
        stat.rsplit_once(')')
            .is_some_and(|(_, rest)| !rest.trim_start().starts_with('Z'))
    })
}

/// Told the Runs it is entrusted, `pdo runner` tidies from its disk what a
/// previous process cloned: a Run gone loses its processes and its
/// workspace, a Run ended its processes only, a live Run nothing.
#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread")]
async fn told_its_runs_the_runner_tidies_every_other_one_from_its_disk() {
    use crate::domain::contract::wire::to_frame;
    use crate::domain::contract::ToRunner;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root");
    let [gone, ended, live] = ["r-gone", "r-ended", "r-live"].map(|run| {
        let workspace = root.join(run);
        std::fs::create_dir_all(workspace.join(".git")).unwrap();
        workspace
    });
    let pids = [
        detached(&gone, "pdo-eor-test-gone"),
        detached(&ended, "pdo-eor-test-ended"),
        detached(&live, "pdo-eor-test-live"),
    ];
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(pids.iter().all(|pid| alive(*pid)));

    let slot = Arc::new(Mutex::new(None));
    let inbound_slot = slot.clone();
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let options =
        super::super::RunnerModeOptions::from_args(&pdo_extension_api::RunnerModeArgs::new(vec![
            "--root".into(),
            root.to_string_lossy().into_owned(),
        ]))
        .unwrap();
    let serving = tokio::spawn(super::super::serve_until(
        options,
        move |inbound: Arc<dyn pdo_extension_api::FrameSink>, _| {
            *slot.lock().unwrap() = Some(inbound);
            Some(Box::new(Mute) as Box<dyn pdo_extension_api::FrameLink>)
        },
        async {
            let _ = stop_rx.await;
        },
    ));
    let inbound = loop {
        if let Some(inbound) = inbound_slot.lock().unwrap().clone() {
            break inbound;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    };
    inbound.frame(to_frame(&ToRunner::Request {
        id: 1,
        request: Box::new(RunnerRequest::EntrustedRuns {
            runs: vec![EntrustedRun::ended("r-ended"), EntrustedRun::live("r-live")],
        }),
    }));

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while (gone.exists() || alive(pids[0]) || alive(pids[1]))
        && std::time::Instant::now() < deadline
    {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(!gone.exists(), "a Run gone loses its workspace");
    assert!(!alive(pids[0]) && !alive(pids[1]), "their processes stop");
    assert!(ended.exists(), "a Run ended keeps its workspace");
    assert!(
        live.exists() && alive(pids[2]),
        "a live Run keeps everything"
    );

    // Stopping, the Runner leaves nothing running in its workspaces.
    stop_tx.send(()).unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(30), serving)
        .await
        .expect("stopped")
        .unwrap()
        .unwrap();
    // Its directory is released before it is a zombie: the Runner may see it
    // stopped just before `alive` does.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while alive(pids[2]) && std::time::Instant::now() < deadline {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(!alive(pids[2]), "a stopping Runner stops what ran there");
}
