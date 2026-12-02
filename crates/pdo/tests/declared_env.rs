//! The declared variables (CORE-382), on a real daemon: the four layers
//! written over HTTP (`/settings/env`, `/projects/{id}/env`, `POST /runs`'s
//! `env`, a node's `env` key), merged by name in a script node's session with
//! their tokens replaced; a reserved name refused at every layer; a secret the
//! session receives but no read returns.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use crate::common::flow::{git_init, post_json, write_pipeline};
use crate::common::TestDaemon;

/// `start → show (script) → end`, the script node declaring its own layer.
const PIPELINE: &str = r#"name: env-layers
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: show
    name: show
    type: script
    env:
      NODE_ONLY: "{node_id}-{iter}"
      OVERRIDDEN: node
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: show, port: in }
  - source: { node: start, port: user_prompt }
    target: { node: end, port: result }
"#;

const SHOWN: &[&str] = &[
    "GREETING",
    "FOO",
    "OVERRIDDEN",
    "NODE_ONLY",
    "SECRET_TOKEN",
    "TARGET",
    "PDO_RUN_ID",
];

async fn daemon() -> TestDaemon {
    TestDaemon::spawn(|repo| {
        write_pipeline(repo, "env-layers", PIPELINE)?;
        let lines: String = SHOWN
            .iter()
            .map(|name| format!("printf '{name}=%s\\n' \"${name}\"\n"))
            .collect();
        std::fs::write(
            repo.join(".pdo/pipelines/env-layers.prompts/show.md"),
            format!(
                "#!/usr/bin/env bash\n{{\n{lines}}} > \"{}/env-$PDO_RUN_ID.txt\"\n",
                repo.join(".pdo").display()
            ),
        )?;
        git_init(repo)
    })
    .await
    .unwrap()
}

async fn put(daemon: &TestDaemon, path: &str, body: Value) -> (u16, Value) {
    let resp = reqwest::Client::new()
        .put(format!("{}{path}", daemon.url()))
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = resp.status().as_u16();
    let text = resp.text().await.unwrap_or_default();
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

async fn create(daemon: &TestDaemon, extra: Value) -> (u16, Value) {
    let mut body = json!({
        "pipeline": "env-layers",
        "input": "go",
        "target_repo": daemon.target_repo(),
    });
    body.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    post_json(daemon, "/runs", body).await
}

/// What the script of `run_id` saw, once it wrote it.
async fn seen(daemon: &TestDaemon, run_id: &str) -> String {
    let file: PathBuf = daemon.repo_root().join(format!(".pdo/env-{run_id}.txt"));
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        if let Ok(text) = std::fs::read_to_string(&file) {
            if text.contains("PDO_RUN_ID=") {
                return text;
            }
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{} never written",
            file.display()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn worktree_of(repo: &Path, run_id: &str) -> String {
    repo.join(".pdo/runs")
        .join(run_id)
        .join("worktree")
        .display()
        .to_string()
}

#[tokio::test]
async fn the_four_layers_merge_by_name_with_their_tokens_and_a_secret_is_never_read_back() {
    let daemon = daemon().await;
    let repo = daemon.target_repo();

    let (status, body) = put(
        &daemon,
        "/settings/env",
        json!([
            { "name": "GREETING", "value": "instance", "secret": false },
            { "name": "FOO", "value": "a", "secret": false },
        ]),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        daemon.get_json("/settings/env").await,
        body,
        "read back as written"
    );
    let (status, project) = post_json(
        &daemon,
        "/projects",
        json!({ "name": "Env", "members": [repo] }),
    )
    .await;
    assert_eq!(status, 201, "{project}");
    let project_id = project["id"].as_str().unwrap().to_string();
    let (status, body) = put(
        &daemon,
        &format!("/projects/{project_id}/env"),
        json!([
            { "name": "GREETING", "value": "projet-{run_id}" },
            { "name": "OVERRIDDEN", "value": "project" },
            { "name": "TARGET", "value": "{run_dir}/target|{worktree}" },
            { "name": "SECRET_TOKEN", "value": "s3cr3t", "secret": true },
        ]),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body[3],
        json!({ "name": "SECRET_TOKEN", "value": null, "secret": true })
    );
    let read = daemon
        .get_json(&format!("/projects/{project_id}/env"))
        .await;
    assert!(!read.to_string().contains("s3cr3t"), "{read}");
    // Saved again without its value, a secret keeps it.
    let (status, _) = put(
        &daemon,
        &format!("/projects/{project_id}/env"),
        json!([
            { "name": "GREETING", "value": "projet-{run_id}" },
            { "name": "OVERRIDDEN", "value": "project" },
            { "name": "TARGET", "value": "{run_dir}/target|{worktree}" },
            { "name": "SECRET_TOKEN", "value": null, "secret": true },
        ]),
    )
    .await;
    assert_eq!(status, 200);

    // The Projet beats the instance, the node beats the Projet, the tokens
    // are this session's, the secret reaches it, the core's stays the core's.
    let (status, created) = create(&daemon, json!({ "project_id": project_id })).await;
    assert_eq!(status, 201, "{created}");
    let run_id = created["run_id"].as_str().unwrap().to_string();
    let text = seen(&daemon, &run_id).await;
    let run_dir = daemon.repo_root().join(".pdo/runs").join(&run_id);
    for line in [
        format!("GREETING=projet-{run_id}"),
        "FOO=a".to_string(),
        "OVERRIDDEN=node".to_string(),
        "NODE_ONLY=show-1".to_string(),
        "SECRET_TOKEN=s3cr3t".to_string(),
        format!(
            "TARGET={}/target|{}",
            run_dir.display(),
            worktree_of(daemon.repo_root(), &run_id)
        ),
        format!("PDO_RUN_ID={run_id}"),
    ] {
        assert!(
            text.lines().any(|l| l == line),
            "{line} missing in:\n{text}"
        );
    }

    // At spawn, frozen masked: the log never holds the secret.
    let events = daemon.get_json(&format!("/runs/{run_id}/events")).await;
    assert!(
        !events.to_string().contains("s3cr3t"),
        "the event log holds the secret"
    );
    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    let declared = run["nodes"]["show"]["declared_env"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let secret = declared
        .iter()
        .find(|v| v["name"] == "SECRET_TOKEN")
        .unwrap();
    assert_eq!(secret["value"], Value::Null);
    assert_eq!(secret["layer"], "project");
    let greeting = declared.iter().find(|v| v["name"] == "GREETING").unwrap();
    assert_eq!(greeting["value"], format!("projet-{run_id}"));
    let node_only = declared.iter().find(|v| v["name"] == "NODE_ONLY").unwrap();
    assert_eq!(node_only["layer"], "node");

    // The Run layer beats the Projet, name by name; the instance fills in.
    let (status, created) = create(
        &daemon,
        json!({ "project_id": project_id, "env": [{ "name": "GREETING", "value": "run" }] }),
    )
    .await;
    assert_eq!(status, 201, "{created}");
    let run_id = created["run_id"].as_str().unwrap().to_string();
    let text = seen(&daemon, &run_id).await;
    assert!(text.lines().any(|l| l == "GREETING=run"), "{text}");
    assert!(text.lines().any(|l| l == "FOO=a"), "{text}");

    // Without a Projet value, the instance's — for the sessions launched after
    // the change only: the earlier Run keeps what it was launched with.
    let (status, _) = put(&daemon, &format!("/projects/{project_id}/env"), json!([])).await;
    assert_eq!(status, 200);
    let (status, created) = create(&daemon, json!({ "project_id": project_id })).await;
    assert_eq!(status, 201, "{created}");
    let text = seen(&daemon, created["run_id"].as_str().unwrap()).await;
    assert!(text.lines().any(|l| l == "GREETING=instance"), "{text}");
    assert!(text.lines().any(|l| l == "SECRET_TOKEN="), "{text}");
    let earlier = daemon.get_json(&format!("/runs/{run_id}")).await;
    assert!(earlier["nodes"]["show"]["declared_env"]
        .to_string()
        .contains("SECRET_TOKEN"));
}

#[tokio::test]
async fn a_reserved_name_is_refused_at_every_layer() {
    let daemon = daemon().await;
    let repo = daemon.target_repo();
    let (status, body) = put(
        &daemon,
        "/settings/env",
        json!([{ "name": "PDO_RUN_ID", "value": "x" }]),
    )
    .await;
    assert_eq!(status, 400, "{body}");
    assert!(
        body["error"].as_str().unwrap().contains("PDO_RUN_ID"),
        "{body}"
    );
    let (_, project) = post_json(
        &daemon,
        "/projects",
        json!({ "name": "Env", "members": [repo] }),
    )
    .await;
    let id = project["id"].as_str().unwrap();
    let (status, body) = put(
        &daemon,
        &format!("/projects/{id}/env"),
        json!([{ "name": "PDO_NODE_ID", "value": "x" }]),
    )
    .await;
    assert_eq!(status, 400, "{body}");
    assert!(
        body["error"].as_str().unwrap().contains("PDO_NODE_ID"),
        "{body}"
    );
    assert_eq!(
        daemon.get_json(&format!("/projects/{id}/env")).await,
        json!([])
    );
    let (status, body) = create(
        &daemon,
        json!({ "env": [{ "name": "HOME", "value": "/x" }] }),
    )
    .await;
    assert_eq!(status, 400, "{body}");
    assert!(body["error"].as_str().unwrap().contains("HOME"), "{body}");
    let (status, _) = put(&daemon, "/projects/nope/env", json!([])).await;
    assert_eq!(status, 404);
}

#[tokio::test]
async fn a_node_env_with_a_reserved_name_is_a_pipeline_that_does_not_parse() {
    let daemon = daemon().await;
    let yaml = PIPELINE.replace("OVERRIDDEN: node", "PDO_RUN_ID: hijack");
    write_pipeline(daemon.repo_root(), "env-layers", &yaml).unwrap();
    let (status, body) = create(&daemon, json!({})).await;
    assert_eq!(status, 400, "{body}");
    assert!(body.to_string().contains("PDO_RUN_ID"), "{body}");
}

/// `pdo …` against the daemon: exit code, stdout, stderr.
async fn pdo(daemon: &TestDaemon, args: &[&str]) -> (Option<i32>, String, String) {
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_pdo"));
    cmd.args(args)
        .env("PDO_DAEMON_URL", daemon.url())
        .env_remove("PDO_RUN_ID")
        .env_remove("PDO_NODE_ID")
        .env_remove("PDO_TOKEN");
    let output = tokio::task::spawn_blocking(move || cmd.output().unwrap())
        .await
        .unwrap();
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[tokio::test]
async fn the_cli_sets_and_shows_each_layer_and_creates_a_run_with_its_own() {
    let daemon = daemon().await;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("env.json");
    std::fs::write(
        &file,
        r#"[{"name":"GREETING","value":"instance"},{"name":"TOKEN","value":"s3cr3t","secret":true}]"#,
    )
    .unwrap();
    let file = file.to_string_lossy().into_owned();
    let (code, out, err) = pdo(&daemon, &["settings", "env", "--file", &file]).await;
    assert_eq!(code, Some(0), "{err}");
    assert_eq!(out, "GREETING=instance\nTOKEN=•••••••• (secret)\n");
    let (_, out, _) = pdo(&daemon, &["settings", "env", "--json"]).await;
    assert!(!out.contains("s3cr3t"), "{out}");

    let (_, project) = post_json(
        &daemon,
        "/projects",
        json!({ "name": "Env", "members": [daemon.target_repo()] }),
    )
    .await;
    let id = project["id"].as_str().unwrap().to_string();
    let (code, out, err) = pdo(&daemon, &["project", "env", &id]).await;
    assert_eq!((code, out.as_str()), (Some(0), "none\n"), "{err}");

    let (code, out, err) = pdo(
        &daemon,
        &[
            "run",
            "create",
            "env-layers",
            "--input",
            "go",
            "--target-repo",
            &daemon.target_repo(),
            "--env",
            "GREETING=run",
        ],
    )
    .await;
    assert_eq!(code, Some(0), "{err}");
    let run_id = out
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .find(|word| word.len() > 15 && word.chars().next().is_some_and(|c| c.is_ascii_digit()))
        .unwrap_or_else(|| panic!("no run id in {out}"))
        .to_string();
    let text = seen(&daemon, &run_id).await;
    assert!(text.lines().any(|l| l == "GREETING=run"), "{text}");

    let (code, _, err) = pdo(
        &daemon,
        &[
            "run",
            "create",
            "env-layers",
            "--input",
            "go",
            "--env",
            "PDO_NODE_ID=x",
        ],
    )
    .await;
    assert_ne!(code, Some(0));
    assert!(err.contains("reserved"), "{err}");
}
