//! The Modèle d'interface of an interactive node at its launch (CORE-627):
//! the file lands in the Run's artifacts at the path the preamble names,
//! byte for byte; the Consigne du modèle follows the author's prompt when it
//! holds text; a launch freezes what it read, so an edit of the pipeline only
//! reaches the next Run; and no commit of the Run carries the file. On the
//! embedded Runner and on a Runner an extension provides, where the file
//! arrives with the seed, before the session reads its prompt.

use std::path::{Path, PathBuf};
use std::time::Duration;

use pdo_pipeline::domain::pipeline::template_sha256;

use crate::common::flow;
use crate::common::TestDaemon;

/// The grilling template the story ships as a test fixture.
const GRILLING: &[u8] = include_bytes!("../../../tests/fixtures/interface-templates/grilling.html");
const USAGE: &str = "Run this grilling in a page as well as in the conversation.";
const PIPELINE: &str = "grill";

/// `node_yaml` with an `interface_template` under its `interactive: true`.
fn with_template(node_yaml: &str, bytes: &[u8], prompt: Option<&str>) -> String {
    let mut field = format!(
        "    interactive: true\n    interface_template:\n      file: grilling.html\n      \
         sha256: {}\n      size: {}\n",
        template_sha256(bytes),
        bytes.len()
    );
    if let Some(prompt) = prompt {
        field.push_str(&format!("      prompt: {prompt:?}\n"));
    }
    assert!(node_yaml.contains("    interactive: true\n"));
    node_yaml.replacen("    interactive: true\n", &field, 1)
}

/// Keep `bytes` as a template of the pipeline `name`, as an upload does.
fn store_template(repo: &Path, name: &str, bytes: &[u8]) {
    let dir = repo
        .join(".pdo/pipelines")
        .join(format!("{name}.prompts/templates"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{}.html", template_sha256(bytes))), bytes).unwrap();
}

/// `<artifacts>/_interface-templates/<node>/iter-1/grilling.html` of `tree`.
fn delivered(tree: &Path, node: &str) -> PathBuf {
    tree.join(".pdo/artifacts/_interface-templates")
        .join(node)
        .join("iter-1/grilling.html")
}

/// The prompt the session of `node` (iteration 1) read.
async fn prompt_of(daemon: &TestDaemon, run_id: &str, node: &str) -> String {
    let resp = reqwest::get(format!(
        "{}/runs/{run_id}/nodes/{node}/prompt?iter=1",
        daemon.url()
    ))
    .await
    .unwrap();
    assert_eq!(resp.status(), 200, "the prompt of {node}");
    resp.text().await.unwrap()
}

/// The paths branch `branch` of `repo` holds.
fn files_of(repo: &Path, branch: &str) -> String {
    flow::git(repo, &["ls-tree", "-r", "--name-only", branch])
}

#[tokio::test]
async fn an_interactive_node_receives_its_template_frozen_at_its_start_never_committed() {
    let daemon = TestDaemon::spawn(|repo: &Path| {
        let yaml = with_template(
            &flow::solo_pipeline_yaml(PIPELINE, true),
            GRILLING,
            Some(USAGE),
        );
        flow::write_pipeline(repo, PIPELINE, &yaml)?;
        store_template(repo, PIPELINE, GRILLING);
        flow::git_init(repo)
    })
    .await
    .unwrap();
    let first = flow::create_run(&daemon, PIPELINE).await;
    flow::wait_node_status(&daemon, &first, "worker", "running").await;

    let file = delivered(&flow::worktree(&daemon, &first), "worker");
    assert_eq!(std::fs::read(&file).unwrap(), GRILLING, "byte for byte");
    let prompt = prompt_of(&daemon, &first, "worker").await;
    assert!(
        prompt.contains(&format!("`{}`", file.display())),
        "the preamble names the file:\n{prompt}"
    );
    assert!(
        prompt.ends_with(&format!(
            "Do the work.\n\n\n---\n\n{USAGE}\n\n---\n\n/pdo-interactive\n"
        )),
        "the usage prompt follows the author's prompt:\n{prompt}"
    );

    // The author replaces the template and clears its usage prompt.
    let v2: &[u8] = b"<!doctype html><html><body>v2</body></html>\n";
    let repo = daemon.repo_root().to_path_buf();
    store_template(&repo, PIPELINE, v2);
    flow::write_pipeline(
        &repo,
        PIPELINE,
        &with_template(&flow::solo_pipeline_yaml(PIPELINE, true), v2, None),
    )
    .unwrap();

    // The NodeRun at work keeps what its start read.
    assert_eq!(std::fs::read(&file).unwrap(), GRILLING);
    assert_eq!(prompt_of(&daemon, &first, "worker").await, prompt);

    // The next Run takes the new template, and no usage prompt.
    let second = flow::create_run(&daemon, PIPELINE).await;
    flow::wait_node_status(&daemon, &second, "worker", "running").await;
    let file_two = delivered(&flow::worktree(&daemon, &second), "worker");
    assert_eq!(std::fs::read(&file_two).unwrap(), v2);
    let prompt_two = prompt_of(&daemon, &second, "worker").await;
    assert!(prompt_two.contains(&format!("`{}`", file_two.display())));
    assert!(!prompt_two.contains(USAGE), "{prompt_two}");
    assert!(prompt_two.ends_with("Do the work.\n\n\n---\n\n/pdo-interactive\n"));

    // Released then completed: the Run's branch never carries the file.
    let release = format!("/runs/{first}/nodes/worker/release");
    let (status, body) = flow::post_json(&daemon, &release, serde_json::json!({})).await;
    assert_eq!(status, 200, "{body}");
    let (status, body) = flow::complete_node(&daemon, &first, "worker").await;
    assert_eq!(status, 200, "{body}");
    flow::wait_run_status(&daemon, &first, "completed").await;
    let files = files_of(&repo, &format!("pdo/run-{first}"));
    assert!(files.contains("lib.rs"), "{files}");
    assert!(
        !files.contains("_interface-templates") && !files.contains("grilling.html"),
        "the Run's branch carries the template:\n{files}"
    );
}

#[tokio::test]
async fn a_node_without_template_or_no_longer_interactive_receives_nothing() {
    let daemon = TestDaemon::spawn(|repo: &Path| {
        // `quiet` kept its template when it stopped being interactive.
        let quiet = with_template(
            &flow::solo_pipeline_yaml("quiet", true),
            GRILLING,
            Some(USAGE),
        )
        .replacen("    interactive: true\n", "    interactive: false\n", 1);
        flow::write_pipeline(repo, "quiet", &quiet)?;
        store_template(repo, "quiet", GRILLING);
        flow::write_pipeline(repo, "plain", &flow::solo_pipeline_yaml("plain", true))?;
        flow::git_init(repo)
    })
    .await
    .unwrap();
    for pipeline in ["quiet", "plain"] {
        let run_id = flow::create_run(&daemon, pipeline).await;
        flow::wait_node_status(&daemon, &run_id, "worker", "running").await;
        let artifacts = flow::worktree(&daemon, &run_id).join(".pdo/artifacts");
        assert!(
            !artifacts.join("_interface-templates").exists(),
            "{pipeline}"
        );
        let prompt = prompt_of(&daemon, &run_id, "worker").await;
        assert!(
            !prompt.contains("## Interface template"),
            "{pipeline}:\n{prompt}"
        );
        assert!(!prompt.contains(USAGE), "{pipeline}:\n{prompt}");
    }
}

mod on_a_provided_runner {
    use super::*;
    use crate::provided_runner::{create_run, fixture_of, runner_worktree, wait_node};
    use crate::provided_runner_resume_point::until;

    /// The session, at its start, records the SHA-256 of the template it
    /// finds (`missing` when there is none), then waits.
    const RECORDS_ITS_TEMPLATE: &str =
        "F=.pdo/artifacts/_interface-templates/w/iter-1/grilling.html; \
         if [ -f \"$F\" ]; then sha256sum \"$F\" | cut -d' ' -f1 > seen.txt; \
         else echo missing > seen.txt; fi; \
         while [ ! -f ASK ]; do sleep 0.2; done; rm ASK; \
         pdo wait-user --message 'go on?'; sleep 600";

    #[tokio::test]
    async fn the_template_arrives_before_the_session_reads_its_prompt_never_pushed() {
        let yaml = with_template(
            &crate::provided_runner::AGENT_YAML.replacen(
                "    type: agent\n",
                "    type: agent\n    interactive: true\n",
                1,
            ),
            GRILLING,
            Some(USAGE),
        );
        let yaml: &'static str = Box::leak(yaml.into_boxed_str());
        let f = fixture_of(yaml, vec![("w", "do it".to_string())], |setup| {
            setup.tmux_cmd = Some(RECORDS_ITS_TEMPLATE.to_string());
        })
        .await;
        store_template(
            f.daemon.repo_root(),
            crate::provided_runner::PIPELINE,
            GRILLING,
        );
        let run_id = create_run(&f.daemon).await;
        wait_node(&f.daemon, &run_id, "w", "running").await;
        let clone = runner_worktree(&f.daemon, &run_id).await;
        until("w at its start", Duration::from_secs(20), || {
            clone.join("seen.txt").is_file()
        })
        .await;
        assert_eq!(
            std::fs::read_to_string(clone.join("seen.txt"))
                .unwrap()
                .trim(),
            template_sha256(GRILLING),
            "the session found the template, byte for byte, as it started"
        );

        let prompt = prompt_of(&f.daemon, &run_id, "w").await;
        assert!(
            prompt.contains(&format!("`{}`", delivered(&clone, "w").display())),
            "the preamble names the Runner's path:\n{prompt}"
        );
        assert!(prompt.contains(&format!(
            "do it\n\n---\n\n{USAGE}\n\n---\n\n/pdo-interactive"
        )));

        // Its Point de reprise, pushed as it waits, carries its work only.
        std::fs::write(clone.join("ASK"), "").unwrap();
        wait_node(&f.daemon, &run_id, "w", "awaiting_user").await;
        let remote = f.daemon.repo_root().join("remote.git");
        let hidden = format!("refs/pdo/runs/{run_id}/w/*");
        let refs = || {
            flow::git(
                &remote,
                &["for-each-ref", "--format=%(refname)", hidden.as_str()],
            )
        };
        until("the Point de reprise", Duration::from_secs(20), || {
            !refs().trim().is_empty()
        })
        .await;
        let point = refs().lines().next().unwrap().to_string();
        let saved = files_of(&remote, &point);
        assert!(saved.contains("seen.txt"), "{saved}");
        assert!(
            !saved.contains("_interface-templates") && !saved.contains("grilling.html"),
            "the Point de reprise carries the template:\n{saved}"
        );
    }
}
