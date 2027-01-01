//! Layer 3a — Switch `when:` clause validation against upstream schema (issue #64).
//!
//! Spawns a real TestDaemon and tests:
//!   1. PUT /pipelines with a Switch `when:` referencing an undeclared field → 400
//!   2. PUT /pipelines with a Switch `when:` referencing a declared field → 200
//!   3. GET then PUT /pipelines with an old `loop` node → kept: only a launch
//!      refuses the retired node types, the editor still opens and saves them
//!   4. The same for a collection of several nodes

use crate::common::TestDaemon;

const PIPELINE_NAME: &str = "switch-val";

const VALID_PIPELINE: &str = r#"name: switch-val
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: reviewer
    name: reviewer
    type: agent
    isolated_worktree: false
    inputs:
      - name: task
    outputs:
      - name: review
        frontmatter:
          verdict:
            type: enum
            allowed: [PASS, FAIL]
  - id: gate
    name: gate
    type: switch
    inputs:
      - name: in
    outputs:
      - name: pass
        when:
          verdict: { eq: PASS }
      - name: default
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: reviewer, port: task }
  - source: { node: reviewer, port: review }
    target: { node: gate, port: in }
  - source: { node: gate, port: pass }
    target: { node: end, port: result }
"#;

const INVALID_PIPELINE: &str = r#"name: switch-val
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: reviewer
    name: reviewer
    type: agent
    isolated_worktree: false
    inputs:
      - name: task
    outputs:
      - name: review
        frontmatter:
          verdict:
            type: enum
            allowed: [PASS, FAIL]
  - id: gate
    name: gate
    type: switch
    inputs:
      - name: in
    outputs:
      - name: pass
        when:
          nonexistent: { eq: PASS }
      - name: default
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: reviewer, port: task }
  - source: { node: reviewer, port: review }
    target: { node: gate, port: in }
  - source: { node: gate, port: pass }
    target: { node: end, port: result }
"#;

fn seed(repo: &std::path::Path) -> anyhow::Result<()> {
    let pipelines_dir = repo.join(".pdo").join("pipelines");
    std::fs::create_dir_all(&pipelines_dir)?;
    std::fs::write(
        pipelines_dir.join(format!("{PIPELINE_NAME}.yaml")),
        VALID_PIPELINE,
    )?;
    git_init_with_commit(repo)?;
    Ok(())
}

fn git_init_with_commit(repo: &std::path::Path) -> anyhow::Result<()> {
    let run = |args: &[&str]| -> anyhow::Result<()> {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(repo)
            .output()?;
        if !out.status.success() {
            anyhow::bail!(
                "git {:?} failed: {}",
                args,
                String::from_utf8_lossy(&out.stderr)
            );
        }
        Ok(())
    };
    run(&["init"])?;
    run(&["config", "user.email", "test@test.com"])?;
    run(&["config", "user.name", "Test"])?;
    run(&["add", "."])?;
    run(&["commit", "-m", "init"])?;
    Ok(())
}

#[tokio::test]
async fn save_rejects_undeclared_when_field() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let client = reqwest::Client::new();

    let resp = client
        .put(format!("{}/pipelines/{PIPELINE_NAME}", daemon.url()))
        .json(&serde_json::json!({
            "yaml": INVALID_PIPELINE,
            "prompts": {}
        }))
        .send()
        .await
        .unwrap();

    assert_eq!(resp.status(), 400);
    let body: serde_json::Value = resp.json().await.unwrap();
    let err = body["error"].as_str().unwrap();
    assert!(
        err.contains("nonexistent") && err.contains("not found in upstream schema"),
        "error should describe the undeclared field: {err}"
    );
}

#[tokio::test]
async fn save_accepts_valid_typed_when_field() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let client = reqwest::Client::new();

    let resp = client
        .put(format!("{}/pipelines/{PIPELINE_NAME}", daemon.url()))
        .json(&serde_json::json!({
            "yaml": VALID_PIPELINE,
            "prompts": {}
        }))
        .send()
        .await
        .unwrap();

    assert_eq!(resp.status(), 200);
}

#[tokio::test]
async fn a_pipeline_with_an_old_loop_node_still_opens_and_saves() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let client = reqwest::Client::new();
    let url = format!("{}/pipelines/{PIPELINE_NAME}", daemon.url());
    let old_loop = r#"name: switch-val
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: laps, name: Laps, type: loop, max_iter: 2, inputs: [{ name: in }, { name: break }], outputs: [{ name: body }, { name: done }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: laps, port: in } }
  - { source: { node: laps, port: done }, target: { node: end, port: result } }
"#;
    let path = daemon
        .repo_root()
        .join(".pdo/pipelines")
        .join(format!("{PIPELINE_NAME}.yaml"));
    std::fs::write(&path, old_loop).unwrap();

    let opened = client.get(&url).send().await.unwrap();
    assert_eq!(opened.status(), 200);
    let opened: serde_json::Value = opened.json().await.unwrap();
    let yaml = opened["yaml"].as_str().expect("the pipeline's YAML");
    assert!(yaml.contains("type: loop"), "{yaml}");

    let saved = client
        .put(&url)
        .json(&serde_json::json!({ "yaml": yaml, "prompts": {} }))
        .send()
        .await
        .unwrap();
    assert_eq!(saved.status(), 200);
    let on_disk = std::fs::read_to_string(&path).unwrap();
    assert!(on_disk.contains("type: loop"), "{on_disk}");
}

#[tokio::test]
async fn a_pipeline_with_a_collection_of_several_nodes_still_opens_and_saves() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let client = reqwest::Client::new();
    let url = format!("{}/pipelines/{PIPELINE_NAME}", daemon.url());
    let two = r#"name: switch-val
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: planner, name: planner, type: agent, inputs: [{ name: task }], outputs: [{ name: out, frontmatter: { items: { type: list } } }] }
  - { id: work, name: work, type: agent, inputs: [{ name: plan }], outputs: [{ name: out }] }
  - { id: check, name: check, type: agent, inputs: [{ name: work }], outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: planner, port: task } }
  - { source: { node: planner, port: out }, target: { node: work, port: plan } }
  - { source: { node: work, port: out }, target: { node: check, port: work } }
  - { source: { node: check, port: out }, target: { node: end, port: result } }
loops:
  - { id: fan, kind: collection, over: items, members: [work, check] }
"#;
    let path = daemon
        .repo_root()
        .join(".pdo/pipelines")
        .join(format!("{PIPELINE_NAME}.yaml"));
    std::fs::write(&path, two).unwrap();

    let opened = client.get(&url).send().await.unwrap();
    assert_eq!(opened.status(), 200);
    let opened: serde_json::Value = opened.json().await.unwrap();
    let yaml = opened["yaml"].as_str().expect("the pipeline's YAML");

    let saved = client
        .put(&url)
        .json(&serde_json::json!({ "yaml": yaml, "prompts": {} }))
        .send()
        .await
        .unwrap();
    assert_eq!(saved.status(), 200);
    let on_disk = std::fs::read_to_string(&path).unwrap();
    let on_disk: serde_yaml::Value = serde_yaml::from_str(&on_disk).unwrap();
    assert_eq!(
        on_disk["loops"][0]["members"],
        serde_yaml::from_str::<serde_yaml::Value>("[work, check]").unwrap()
    );
}
