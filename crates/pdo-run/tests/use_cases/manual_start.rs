//! A node started by hand (the Start button, `start_node`: the only way an
//! on-demand node starts) runs as the pipeline would have run it: the same
//! agent, model, effort, skills, attachments, prompt and environment.

use std::path::PathBuf;
use std::sync::{mpsc, Arc};
use std::time::Duration;

use pdo_harness::agent_choice::{AgentChoice, ResolvedCombo};
use pdo_kernel::Actor;
use pdo_run::application::ports::InstanceDefaults;
use pdo_run::application::scheduler::advance::advance_run;
use pdo_run::application::start_node::StartNode;
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::{NodeStatus, RunStatus};
use pdo_runner::adapters::embedded::{testing::registry_over, EmbeddedOptions};
use pdo_workspace::domain::project::{Project, StoredSetting};
use pretty_assertions::assert_eq;
use serde_json::{json, Value};

use crate::end_race::send;
use crate::fakes::*;

/// The harnesses of the user's descriptor file. `sh` is on every machine:
/// `claude`, whose session PDO pins and whose dialogs it watches, and `probe`,
/// which has neither, launch through it. `boxed` is in the sandbox image alone.
const HARNESSES: &str = r#"harnesses:
  claude:
    binary: sh
    launch: ["exec", "sh", "claude", "--model {model}", "--effort {effort}", "--session-id {session_id}", "{prompt}"]
  probe:
    binary: sh
    launch: ["exec", "sh", "probe", "--model {model}", "--effort {effort}", "{prompt}"]
    env: { PROBE: "1" }
  boxed:
    binary: pdo-not-on-the-host
    launch: ["exec", "pdo-not-on-the-host", "--model {model}", "{prompt}"]
"#;

/// Where the choice of the agent comes from, and what else the Run carries.
#[derive(Default)]
struct Setup {
    /// Lines added to the node `worker` of the pipeline, fed by `Start`.
    worker: &'static str,
    /// `worker` is a `script` node.
    script: bool,
    /// `worker` works in a sub-worktree of its own.
    isolated: bool,
    /// The Run is sandboxed, its container up behind this `docker`: `true`
    /// finds every binary in it, `false` none.
    docker: Option<&'static str>,
    /// Fields added to the `RunStarted`.
    run: Value,
    /// The profile the Run's author chose for their executions.
    actor_profile: Option<&'static str>,
    project: Option<AgentChoice>,
    instance: Option<AgentChoice>,
}

/// What the session of `worker` was given.
#[derive(Debug, PartialEq)]
struct Given {
    /// Its `NodeStarted`, without the values that differ by nature.
    started: Value,
    pins_a_session: bool,
    working_dir: PathBuf,
    script: String,
    env: Vec<(String, String)>,
    prompt: String,
    skills: Vec<(PathBuf, Vec<String>)>,
    dialogs_watched: bool,
}

fn profile(id: &str) -> AgentChoice {
    AgentChoice::Profile {
        profile_id: id.into(),
    }
}

/// A Run ready to launch `worker`, over a tmux that records its sessions.
struct Seeded {
    w: World,
    tmux: Arc<FakeTmux>,
    /// Where the harnesses are declared, there as long as the daemon is.
    home: tempfile::TempDir,
}

async fn seeded(setup: &Setup) -> Seeded {
    let home = tempfile::tempdir().unwrap();
    let harnesses = home.path().join(".pdo/harnesses");
    std::fs::create_dir_all(&harnesses).unwrap();
    std::fs::write(harnesses.join("descriptors.yaml"), HARNESSES).unwrap();
    let tmux = Arc::new(FakeTmux::default());
    let w = world_on(registry_over(
        tmux.clone(),
        EmbeddedOptions {
            daemon_port: 6172,
            tmux_cmd_override: None,
            docker_cmd_override: setup.docker.map(Into::into),
            sandbox_home_override: Some(home.path().to_path_buf()),
            pdo_bin_override: None,
            private_dirs: None,
        },
    ));

    let combo = |harness: &str, model: &str, effort: Option<&str>| ResolvedCombo {
        harness: harness.into(),
        model: Some(model.into()),
        effort: effort.map(Into::into),
    };
    w.settings.profiles.lock().unwrap().extend([
        ("cheap".into(), combo("probe", "small", Some("low"))),
        ("deep".into(), combo("claude", "large", Some("max"))),
    ]);
    if let Some(id) = setup.actor_profile {
        let author = (Actor::LocalOperator, id.to_string());
        w.settings.actor_defaults.lock().unwrap().push(author);
    }
    if let Some(choice) = &setup.project {
        let mut project = Project::named("p1", "Alpha");
        project.agent_choice = Some(StoredSetting(serde_json::to_string(choice).unwrap()));
        w.projects.0.lock().unwrap().push(project);
    }
    *w.settings.defaults.lock().unwrap() = Some(InstanceDefaults {
        agent_choice: setup.instance.clone(),
        ..Default::default()
    });
    w.skills.bank.lock().unwrap().extend([
        ("s-run".to_string(), "grilling".to_string()),
        ("s-node".to_string(), "tdd".to_string()),
        ("pdo-components".to_string(), "pdo-components".to_string()),
    ]);

    let mut run = json!({
        "created_by": Actor::LocalOperator,
        "project_id": setup.project.as_ref().map(|_| "p1"),
    });
    for (key, value) in setup.run.as_object().into_iter().flatten() {
        run[key] = value.clone();
    }
    if setup.docker.is_some() {
        run["sandbox"] = json!("full");
        run["sandbox_entries"] = json!([]);
    }
    if setup.isolated {
        relay_repository(&w);
        git(&w, &["branch", "pdo/run-r1"]);
    }
    seed_relay_with(&w, "r1", run).await;
    if setup.docker.is_some() {
        let up = event("r1", EventKind::SandboxPrepReady, None);
        w.runs.append_event().execute(&up).await.unwrap();
    }
    let worker = "  - id: worker\n    name: Worker\n";
    let mut yaml = RELAY.replacen(worker, &format!("{worker}{}", setup.worker), 1);
    if setup.script {
        yaml = yaml.replacen("type: agent", "type: script", 1);
    }
    if setup.isolated {
        yaml = yaml.replacen("isolated_worktree: false", "isolated_worktree: true", 1);
    }
    std::fs::write(w.repo.path().join(".pdo/runs/r1/pipeline.yaml"), yaml).unwrap();
    let input = worktree(&w, "r1").join(".pdo/artifacts/_input");
    std::fs::create_dir_all(&input).unwrap();
    for (name, content) in [("output.md", "go\n"), ("screen.png", ""), ("data.csv", "")] {
        std::fs::write(input.join(name), content).unwrap();
    }

    Seeded { w, tmux, home }
}

fn git(w: &World, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(w.repo.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// The Start button: its status and its answer.
async fn start_by_hand(w: &World) -> (u16, Value) {
    let start = StartNode {
        run_id: "r1".into(),
        node_id: "worker".into(),
    };
    let answer = w.runs.start_node(&Actor::LocalOperator, start).await;
    let status = answer.status().as_u16();
    let body = axum::body::to_bytes(answer.into_body(), usize::MAX).await;
    (status, serde_json::from_slice(&body.unwrap()).unwrap())
}

/// Launch `worker` in a fresh world, by the pipeline or by hand.
async fn launch(setup: &Setup, by_hand: bool) -> Given {
    let Seeded { w, tmux, home } = seeded(setup).await;
    if by_hand {
        let (status, answer) = start_by_hand(&w).await;
        assert_eq!(status, 200, "{answer}");
    } else {
        advance_run(&w.runs, "r1").await;
    }

    let root = w.repo.path().to_string_lossy().into_owned();
    let events = w.store.events.lock().unwrap().clone();
    let started: Vec<_> = events
        .iter()
        .filter(|e| e.kind == EventKind::NodeStarted)
        .collect();
    assert_eq!(started.len(), 1, "one launch");
    let mut payload = started[0].payload.clone().unwrap();
    // A fresh id per launch, and what only a start by hand records: who asked
    // for it, and the inputs they may override.
    let fields = payload.as_object_mut().unwrap();
    let session_id = fields.remove("session_id");
    fields.remove("actor");
    fields.remove("input_paths");
    let session_id = session_id.and_then(|id| id.as_str().map(String::from));
    let commit = setup.isolated.then(|| git(&w, &["rev-parse", "HEAD"]));
    let same = |text: &str| {
        let text = text
            .replace(&root, "<repo>")
            .replace(&*home.path().to_string_lossy(), "<home>");
        let text = match &commit {
            Some(commit) => text.replace(commit, "<commit>"),
            None => text,
        };
        match &session_id {
            Some(id) => text.replace(id, "<session>"),
            None => text,
        }
    };

    let (session, dir, script) = tmux.opened.lock().unwrap()[0].clone();
    // Only the pipeline's launch is finished by the next daemon when a stop
    // cuts it: its session first deletes what says it never opened.
    let script = match script.split_once('\n') {
        Some((first, rest)) if first.contains("/.unopened-") => {
            assert!(!by_hand && first.starts_with("rm -f -- "), "{first}");
            rest.to_string()
        }
        _ => script,
    };
    let mut env = tmux.env.lock().unwrap()[&session].clone();
    env.sort();
    let prompt = dir.join(".pdo/prompts/worker-iter-1.md");
    let delivered = w.skills.delivered.lock().unwrap().clone();
    Given {
        started: serde_json::from_str(&same(&payload.to_string())).unwrap(),
        pins_a_session: session_id.is_some(),
        working_dir: same(&dir.to_string_lossy()).into(),
        script: same(&script),
        env: env.iter().map(|(k, v)| (k.clone(), same(v))).collect(),
        prompt: same(&std::fs::read_to_string(prompt).unwrap()),
        skills: delivered
            .into_iter()
            .map(|(dir, ids)| (same(&dir.to_string_lossy()).into(), ids))
            .collect(),
        dialogs_watched: w.runs.dialog_watch().watches(&session),
    }
}

/// `worker` launched both ways: the same session, handed back.
async fn launched_alike(case: &str, setup: Setup) -> Given {
    let by_the_pipeline = launch(&setup, false).await;
    let by_hand = launch(&setup, true).await;
    assert_eq!(by_hand, by_the_pipeline, "{case}: by hand, by the pipeline");
    by_hand
}

#[tokio::test]
async fn a_node_started_by_hand_gets_its_own_agent_skills_and_attachments() {
    let setup = Setup {
        worker:
            "    agent_choice: { mode: custom, harness: probe, model: tiny, effort: high }\n    \
                 skills:\n      - { id: s-node, name: tdd }\n      - { id: s-gone, name: gone }\n",
        run: json!({ "frozen_skills": [{ "id": "s-run", "name": "grilling", "tiers": ["run"] }] }),
        ..Default::default()
    };
    let given = launched_alike("the node's own choice", setup).await;

    let started = &given.started;
    assert_eq!(
        [
            &started["harness"],
            &started["model"],
            &started["effort"],
            &started["agent_tier"],
            &started["agent_custom"],
        ],
        [
            &json!("probe"),
            &json!("tiny"),
            &json!("high"),
            &json!("node"),
            &json!(true)
        ]
    );
    let launched = &given.script;
    assert!(
        launched.contains("exec sh probe")
            && launched.contains("tiny")
            && launched.contains("high"),
        "{launched}"
    );
    let tree = PathBuf::from("<repo>/.pdo/runs/r1/worktree");
    assert_eq!(
        given.skills,
        [(
            tree,
            ["s-run", "s-node", "pdo-components"]
                .map(String::from)
                .to_vec()
        )]
    );
    assert_eq!(started["missing_skills"][0]["name"], "gone");
    for attachment in ["screen.png", "data.csv"] {
        assert!(given.prompt.contains(attachment), "{}", given.prompt);
    }
}

#[tokio::test]
async fn a_node_started_by_hand_follows_every_tier_that_can_choose_its_agent() {
    let run_of = |choice: AgentChoice| json!({ "agent_choice": choice });
    let cases = [
        (
            "its profile",
            Setup {
                worker: "    agent_choice: { mode: profile, profile_id: cheap }\n",
                run: run_of(profile("deep")),
                ..Default::default()
            },
            ["probe", "small", "low", "node"],
        ),
        (
            "the harness an older pipeline pins",
            Setup {
                worker: "    pin_harness: probe\n    harnesses: { probe: { model: old, effort: low } }\n",
                run: run_of(profile("deep")),
                ..Default::default()
            },
            ["probe", "old", "low", "node"],
        ),
        (
            "the Run's",
            Setup {
                run: run_of(profile("cheap")),
                project: Some(profile("deep")),
                ..Default::default()
            },
            ["probe", "small", "low", "run"],
        ),
        (
            "the Projet's",
            Setup {
                project: Some(profile("cheap")),
                actor_profile: Some("deep"),
                ..Default::default()
            },
            ["probe", "small", "low", "project"],
        ),
        (
            "the author's",
            Setup {
                actor_profile: Some("cheap"),
                instance: Some(profile("deep")),
                ..Default::default()
            },
            ["probe", "small", "low", "actor"],
        ),
        (
            "the instance's",
            Setup {
                instance: Some(profile("deep")),
                ..Default::default()
            },
            ["claude", "large", "max", "instance"],
        ),
    ];
    for (case, setup, expected) in cases {
        let given = launched_alike(case, setup).await;
        let started = &given.started;
        let agent = ["harness", "model", "effort", "agent_tier"]
            .map(|key| started[key].as_str().unwrap_or_default().to_string());
        assert_eq!(agent, expected, "{case}");
        // `claude` alone pins a session and may stop on a dialog at start.
        let on_claude = expected[0] == "claude";
        assert_eq!(given.pins_a_session, on_claude, "{case}");
        assert_eq!(given.dialogs_watched, on_claude, "{case}");
    }
}

#[tokio::test]
async fn a_script_started_by_hand_launches_no_agent() {
    let setup = Setup {
        script: true,
        run: json!({ "agent_choice": profile("cheap") }),
        ..Default::default()
    };
    let given = launched_alike("a script", setup).await;
    assert_eq!(given.started["harness"], Value::Null);
    assert_eq!(given.skills, []);
}

#[tokio::test]
async fn an_isolated_node_started_by_hand_works_in_its_own_tree_with_its_skills() {
    let setup = Setup {
        worker: "    agent_choice: { mode: profile, profile_id: cheap }\n",
        isolated: true,
        ..Default::default()
    };
    let given = launched_alike("an isolated node", setup).await;
    let tree = PathBuf::from("<repo>/.pdo/runs/r1/nodes/worker/iter-1");
    assert_eq!(given.working_dir, tree);
    assert_eq!(given.skills, [(tree, vec!["pdo-components".to_string()])]);
    assert_eq!(given.started["base_sha"], "<commit>");
    assert!(given.started["provisioning_plan"].is_object());
}

#[tokio::test]
async fn a_node_started_by_hand_runs_on_a_harness_of_its_sandbox_image() {
    let setup = Setup {
        worker: "    agent_choice: { mode: custom, harness: boxed, model: tiny }\n",
        docker: Some("true"),
        ..Default::default()
    };
    let given = launched_alike("a harness the host lacks", setup).await;
    assert_eq!(given.started["harness"], "boxed");
    assert!(given.script.contains("pdo-not-on-the-host"));
}

/// Start answers why, and leaves the Run as it was: the user fixes the cause
/// and presses it again.
#[tokio::test]
async fn a_start_by_hand_that_cannot_launch_says_why_and_records_nothing() {
    let on = |harness: &'static str, docker| Setup {
        worker: harness,
        docker,
        isolated: docker.is_none(),
        ..Default::default()
    };
    let boxed = "    agent_choice: { mode: custom, harness: boxed }\n";
    let probe = "    agent_choice: { mode: custom, harness: probe }\n";
    let unknown = "    agent_choice: { mode: custom, harness: nope }\n";
    let cases = [
        (on(boxed, None), "harness `boxed` not found on Runner"),
        (on(boxed, Some("false")), "absent from the sandbox image"),
        (on(unknown, None), "unknown harness 'nope'"),
        (on(probe, None), "skill delivery failed for worker"),
    ];
    for (setup, why) in cases {
        let Seeded {
            w,
            tmux,
            home: _home,
        } = seeded(&setup).await;
        *w.skills.broken.lock().unwrap() = true;
        let before = kinds(&w, "r1");
        let (status, answer) = start_by_hand(&w).await;
        assert_eq!(status, 400, "{answer}");
        let error = answer["error"].as_str().unwrap();
        assert!(error.contains(why) && error.contains("worker"), "{error}");
        assert_eq!(kinds(&w, "r1"), before, "{why}");
        assert!(tmux.opened.lock().unwrap().is_empty(), "{why}");
        if setup.isolated {
            let branches = git(&w, &["branch", "--format=%(refname:short)"]);
            assert_eq!(branches, "main\npdo/run-r1", "{why}");
        }
    }
}

/// Two clicks at once, then a third on the running node: one session, one
/// `NodeStarted`, and the refused ones leave nothing behind.
#[tokio::test]
async fn a_node_started_by_hand_twice_launches_once() {
    let setup = Setup {
        worker: "    agent_choice: { mode: custom, harness: boxed, model: tiny }\n",
        docker: Some("true"),
        ..Default::default()
    };
    let Seeded {
        w,
        tmux,
        home: _home,
    } = seeded(&setup).await;
    let (one, other) = tokio::join!(start_by_hand(&w), start_by_hand(&w));
    let refused = (409, json!({ "error": "node is already running" }));
    let answers = [one, other];
    assert!(answers.iter().any(|a| a.0 == 200), "{answers:?}");
    assert!(answers.contains(&refused), "{answers:?}");

    let log = kinds(&w, "r1");
    assert_eq!(start_by_hand(&w).await, refused);
    assert_eq!(kinds(&w, "r1"), log);
    let starts = log.iter().filter(|k| **k == EventKind::NodeStarted);
    assert_eq!(starts.count(), 1, "{log:?}");
    assert_eq!(tmux.opened.lock().unwrap().len(), 1);
    assert_eq!(w.skills.delivered.lock().unwrap().len(), 1);
}

/// Its session cannot be opened: Start says the whole cause, the history keeps
/// it, nothing it made stays behind, and the next Start is a new lap.
#[tokio::test]
async fn a_start_by_hand_whose_launch_fails_says_its_whole_cause() {
    let setup = Setup {
        worker: "    agent_choice: { mode: custom, harness: probe }\n",
        isolated: true,
        ..Default::default()
    };
    let Seeded {
        w,
        tmux,
        home: _home,
    } = seeded(&setup).await;
    *tmux.refusal.lock().unwrap() = Some(("seed batch 1/1", "no space left on device"));

    let (status, answer) = start_by_hand(&w).await;
    assert_eq!(status, 500, "{answer}");
    let why = "for node worker: seed batch 1/1: no space left on device";
    let error = answer["error"].as_str().unwrap();
    assert!(error.ends_with(why), "{error}");

    let events = w.store.events.lock().unwrap().clone();
    let last = events.last().unwrap();
    assert_eq!(last.kind, EventKind::NodeInterrupted);
    assert_eq!(
        (last.node_id.as_deref(), last.iter),
        (Some("worker"), Some(1))
    );
    let payload = last.payload.as_ref().unwrap();
    assert_eq!(payload["reason"], format!("spawn_aborted: {error}"));
    assert_eq!(payload["reason_code"], "spawn_aborted");
    let run = state(&w, "r1");
    assert_eq!(run.status, RunStatus::AwaitingUser);
    assert_eq!(run.nodes["worker"].status, NodeStatus::Interrupted);
    let branches = git(&w, &["branch", "--format=%(refname:short)"]);
    assert_eq!(branches, "main\npdo/run-r1");

    *tmux.refusal.lock().unwrap() = None;
    let again = start_by_hand(&w).await;
    assert_eq!(again, (200, json!({ "ok": true, "iter": 2 })));
    assert_eq!(state(&w, "r1").status, RunStatus::Running);
}

/// A session of this very start is already up: the node runs, and Start says
/// so without interrupting it.
#[tokio::test]
async fn a_start_by_hand_that_finds_its_session_up_leaves_the_node_running() {
    let setup = Setup {
        worker: "    agent_choice: { mode: custom, harness: probe }\n",
        ..Default::default()
    };
    let Seeded {
        w,
        tmux,
        home: _home,
    } = seeded(&setup).await;
    let session = pdo_session::domain::names::node_session_name("r1", "worker", 1);
    let attempt = pdo_session::domain::launch::ATTEMPT_ENV.to_string();
    let env = vec![(attempt, "1".to_string())];
    tmux.env.lock().unwrap().insert(session.clone(), env);
    tmux.live.lock().unwrap().insert(session);
    *tmux.refusal.lock().unwrap() = Some(("tmux new-session", "duplicate session"));

    let answer = start_by_hand(&w).await;
    assert_eq!(answer, (409, json!({ "error": "node is already running" })));
    assert_eq!(kinds(&w, "r1").last(), Some(&EventKind::NodeStarted));
    let run = state(&w, "r1");
    assert_eq!(run.nodes["worker"].status, NodeStatus::Running);
}

/// A Pause written while the Start prepares its launch: Start says why it is
/// refused, whichever door asked, and leaves nothing: no event, not even the
/// audit of the command, no session, no sub-worktree. The Run resumed, the same
/// Start goes through.
#[tokio::test]
async fn a_start_by_hand_overtaken_by_a_pause_is_refused_and_opens_no_session() {
    let setup = Setup {
        worker: "    agent_choice: { mode: custom, harness: probe }\n",
        isolated: true,
        ..Default::default()
    };
    for by_command in [false, true] {
        let Seeded {
            w,
            tmux,
            home: _home,
        } = seeded(&setup).await;
        let mut expected = kinds(&w, "r1");
        expected.push(EventKind::RunPaused);
        *w.store.overtaken_by.lock().unwrap() = vec![event("r1", EventKind::RunPaused, None)];

        let (status, answer) = if by_command {
            let start = json!({ "kind": "start_node", "node_id": "worker" });
            send(&w, start).await.await.unwrap()
        } else {
            start_by_hand(&w).await
        };
        assert_eq!(status, 409, "{answer}");
        let error = answer["error"].as_str().unwrap();
        assert!(error.contains("run r1 is Paused"), "{error}");
        assert_eq!(kinds(&w, "r1"), expected);
        assert!(tmux.opened.lock().unwrap().is_empty());
        let branches = git(&w, &["branch", "--format=%(refname:short)"]);
        assert_eq!(branches, "main\npdo/run-r1");

        let resumed = event("r1", EventKind::RunResumed, None);
        w.runs.append_event().execute(&resumed).await.unwrap();
        let again = start_by_hand(&w).await;
        assert_eq!(again, (200, json!({ "ok": true, "iter": 1 })));
        assert_eq!(tmux.opened.lock().unwrap().len(), 1);
    }
}

/// The start cannot be written to the log: no session opens without it, and
/// Start says the error.
#[tokio::test]
async fn a_start_by_hand_the_log_does_not_hold_opens_no_session() {
    let setup = Setup {
        worker: "    agent_choice: { mode: custom, harness: probe }\n",
        isolated: true,
        ..Default::default()
    };
    let Seeded {
        w,
        tmux,
        home: _home,
    } = seeded(&setup).await;
    let before = kinds(&w, "r1");
    *w.store.failing_summary.lock().unwrap() = true;

    let (status, answer) = start_by_hand(&w).await;
    assert_eq!(status, 500, "{answer}");
    let error = answer["error"].as_str().unwrap();
    assert!(error.contains("failed to write the run summary"), "{error}");
    assert_eq!(kinds(&w, "r1"), before);
    assert!(tmux.opened.lock().unwrap().is_empty());
    let branches = git(&w, &["branch", "--format=%(refname:short)"]);
    assert_eq!(branches, "main\npdo/run-r1");
}

/// A launch may take minutes on a Runner that does not answer: meanwhile the
/// nodes of the other Runs start, and this one is reserved already.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_start_by_hand_whose_launch_does_not_answer_holds_no_other_run_back() {
    let setup = Setup {
        worker: "    agent_choice: { mode: custom, harness: probe }\n",
        ..Default::default()
    };
    let Seeded {
        w,
        tmux,
        home: _home,
    } = seeded(&setup).await;
    seed_relay(&w, "r2").await;
    std::fs::copy(
        w.repo.path().join(".pdo/runs/r1/pipeline.yaml"),
        w.repo.path().join(".pdo/runs/r2/pipeline.yaml"),
    )
    .unwrap();
    let (reached, launching) = tokio::sync::oneshot::channel();
    let (answer, answered) = mpsc::channel::<()>();
    *tmux.on_opening.lock().unwrap() = Some(Box::new(move || {
        let _ = reached.send(());
        // Also ends when the test fails, its sender dropped.
        tokio::task::block_in_place(|| answered.recv()).ok();
    }));

    let runs = w.runs.clone();
    let slow = tokio::spawn(async move {
        let start = StartNode {
            run_id: "r1".into(),
            node_id: "worker".into(),
        };
        let answer = runs.start_node(&Actor::LocalOperator, start).await;
        answer.status().as_u16()
    });
    launching.await.unwrap();

    let other = tokio::time::timeout(Duration::from_secs(10), advance_run(&w.runs, "r2")).await;
    let opened = |run: &str| {
        let session = pdo_session::domain::names::node_session_name(run, "worker", 1);
        let opened = tmux.opened.lock().unwrap();
        opened.iter().filter(|(name, ..)| *name == session).count()
    };
    let while_launching = (other.is_ok(), opened("r2"), opened("r1"));
    let again = tokio::time::timeout(Duration::from_secs(10), start_by_hand(&w)).await;
    drop(answer);
    assert_eq!(slow.await.unwrap(), 200);
    assert_eq!(while_launching, (true, 1, 0));
    let refused = (409, json!({ "error": "node is already running" }));
    assert_eq!(again.ok(), Some(refused));
    assert_eq!(opened("r1"), 1);
}
