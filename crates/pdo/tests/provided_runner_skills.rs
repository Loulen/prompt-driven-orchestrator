//! The skills of a node on a Runner an extension provides (CORE-507,
//! ADR-0062): an isolated node receives its skills in its sub-worktree on
//! the Runner, which only exists there; a node of the Run's worktree too.
//! Neither its commits, the Run's branch, nor its Point de reprise carry
//! them.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::json;

use crate::common::flow::git;
use crate::common::TestDaemon;
use crate::provided_runner::{
    create_run, fixture_of, run_state, runner_worktree, wait_node, Fixture, AGENT_YAML,
};
use crate::provided_runner_resume_point::{completes, until};

/// The agent session: leaves a work file, waits for `ASK`, declares a wait
/// (its Point de reprise pushed), then on `GO` writes its output and
/// completes. Its outputs go to the Run's worktree, three levels up from an
/// isolated node's sub-worktree (`nodes/w/iter-1`).
const WORKS_ASKS_THEN_ENDS: &str =
    "case \"$PWD\" in */nodes/w/iter-1) A=../../../worktree/.pdo/artifacts;; \
     *) A=.pdo/artifacts;; esac; \
     echo 'the work' > work.txt; \
     while [ ! -f ASK ]; do sleep 0.2; done; rm ASK; \
     pdo wait-user --message 'go on?'; \
     while [ ! -f GO ]; do sleep 0.2; done; rm GO; \
     mkdir -p $A/w/iter-1/out; echo done > $A/w/iter-1/out/output.md; \
     pdo complete; sleep 600";

/// `start → w → end`, `w` an agent in a sub-worktree of its own.
const ISOLATED_YAML: &str = r#"name: two-on-runner
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: w
    name: w
    type: agent
    isolated_worktree: true
    outputs:
      - name: out
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: w, port: in }
  - source: { node: w, port: out }
    target: { node: end, port: result }
"#;

/// The Run on the provided Runner, with skill `tdd` selected at the instance.
async fn fixture(yaml: &'static str) -> Fixture {
    let f = fixture_of(yaml, vec![("w", "do it".to_string())], |setup| {
        setup.tmux_cmd = Some(WORKS_ASKS_THEN_ENDS.to_string());
        setup.completion_wait_ms = 1_500;
    })
    .await;
    let created: serde_json::Value = reqwest::Client::new()
        .post(format!("{}/settings/skills", f.daemon.url()))
        .json(&json!({ "content": "---\nname: tdd\ndescription: test first\n---\n\n# tdd\n" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let selected = reqwest::Client::new()
        .put(format!("{}/settings", f.daemon.url()))
        .json(&json!({ "skills": [{ "id": created["id"], "name": "tdd" }] }))
        .send()
        .await
        .unwrap();
    assert_eq!(selected.status(), 200);
    f
}

fn remote(daemon: &TestDaemon) -> PathBuf {
    daemon.repo_root().join("remote.git")
}

/// The paths `rev` holds on the remote.
fn files_of(daemon: &TestDaemon, rev: &str) -> String {
    git(&remote(daemon), &["ls-tree", "-r", "--name-only", rev])
}

fn assert_no_skill(what: &str, files: &str) {
    assert!(
        !files.contains(".agents/") && !files.contains(".claude/"),
        "{what} carries delivered skills:\n{files}"
    );
}

/// `tdd` and `pdo-components` in both locations of `tree`.
fn assert_skills_in(tree: &Path) {
    for name in ["tdd", "pdo-components"] {
        for dir in [".agents/skills", ".claude/skills"] {
            assert!(
                tree.join(dir).join(name).join("SKILL.md").is_file(),
                "{dir}/{name} missing in {}",
                tree.display()
            );
        }
    }
}

/// What git sees untracked in `tree`: the node's work and PDO's own
/// `.pdo/`, never a delivered skill.
fn assert_untracked_is_the_work(tree: &Path) {
    let status = git(tree, &["status", "--porcelain"]);
    assert!(status.contains("?? work.txt"), "{status}");
    assert_no_skill("git status", &status);
}

/// `w` asked, its Point de reprise (`hidden`) pushed without the skills;
/// then told to end, the Run completes and neither `branches` carries them.
async fn ends_without_its_skills(f: &Fixture, run_id: &str, tree: &Path, hidden: &str) {
    std::fs::write(tree.join("ASK"), "").unwrap();
    wait_node(&f.daemon, run_id, "w", "awaiting_user").await;
    let refs = |pattern: &str| {
        git(
            &remote(&f.daemon),
            &["for-each-ref", "--format=%(refname)", pattern],
        )
    };
    until("the Point de reprise", Duration::from_secs(20), || {
        !refs(hidden).trim().is_empty()
    })
    .await;
    let point = refs(hidden).lines().next().unwrap().to_string();
    let saved = files_of(&f.daemon, &point);
    assert!(saved.contains("work.txt"), "{saved}");
    assert_no_skill("the Point de reprise", &saved);

    std::fs::write(tree.join("GO"), "").unwrap();
    assert_eq!(completes(f, run_id).await, "done\n");
    let branches = refs("refs/heads/pdo/");
    assert!(!branches.trim().is_empty());
    for branch in branches.lines() {
        let files = files_of(&f.daemon, branch);
        assert!(files.contains("work.txt"), "{branch}: {files}");
        assert_no_skill(branch, &files);
    }
}

#[tokio::test]
async fn an_isolated_node_receives_its_skills_in_its_sub_worktree_on_the_runner() {
    let f = fixture(ISOLATED_YAML).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let run = run_state(&f.daemon, &run_id).await;
    let sub = pdo_workspace::domain::worktree_layout::sub_worktree_path(
        Path::new(run["runner_workspace"].as_str().unwrap()),
        &run_id,
        "w",
        1,
    );
    until(
        "w at work in its sub-worktree",
        Duration::from_secs(20),
        || sub.join("work.txt").is_file(),
    )
    .await;
    assert_skills_in(&sub);
    assert_untracked_is_the_work(&sub);

    ends_without_its_skills(&f, &run_id, &sub, &format!("refs/pdo/runs/{run_id}/w/1")).await;
}

#[tokio::test]
async fn a_node_of_the_runs_worktree_receives_its_skills_never_committed_on_the_runner() {
    let f = fixture(AGENT_YAML).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    until(
        "w at work in the Run's worktree",
        Duration::from_secs(20),
        || clone.join("work.txt").is_file(),
    )
    .await;
    assert_skills_in(&clone);
    assert_untracked_is_the_work(&clone);

    ends_without_its_skills(&f, &run_id, &clone, &format!("refs/pdo/runs/{run_id}/w/*")).await;
}
