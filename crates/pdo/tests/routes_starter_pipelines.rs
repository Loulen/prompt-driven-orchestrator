//! Layer 4 (ADR-0080) — the setup of the starter pipelines (CORE-521)
//! through the real daemon: `POST /starter-pipelines/setup` imports the
//! embedded setup pipeline when the registry has none (a test pipeline), keeps
//! one the team edited, creates the Run d'initialisation in the Projet on the
//! branch asked for, and asks `run` × `create` and `pipeline` × `create` in
//! that Projet: a refusal creates nothing. `pdo starter-pipelines setup` is
//! its thin client.

use std::process::Command;

use serde_json::{json, Value};

use crate::common::flow::{post_json, seed_solo};
use crate::common::TestDaemon;
use crate::test_extension::{Control, Refusal, TestExtension};

const SETUP: &str = "setup-starter-pipelines";

/// A daemon with the test extension, and a Projet holding its repository,
/// which has a `develop` branch.
async fn daemon() -> (TestDaemon, Control, String) {
    let (ext, control) = TestExtension::new(Refusal::Nothing);
    let daemon = TestDaemon::spawn_configured(
        |repo| seed_solo(repo, &[("solo", false)]),
        move |root, config| {
            config.sandbox_home_override = Some(root.join("home"));
            pdo::compose(config, ext.boxed(), None).unwrap();
        },
    )
    .await
    .unwrap();
    let git = Command::new("git")
        .args(["branch", "develop"])
        .current_dir(daemon.repo_root())
        .output()
        .unwrap();
    assert!(git.status.success(), "{git:?}");
    let (status, project) = post_json(
        &daemon,
        "/projects",
        json!({ "name": "Payments", "members": [daemon.target_repo()] }),
    )
    .await;
    assert_eq!(status, 201, "{project}");
    let project = project["id"].as_str().unwrap().to_string();
    (daemon, control, project)
}

async fn set_up(daemon: &TestDaemon, body: Value) -> (u16, Value) {
    post_json(daemon, "/starter-pipelines/setup", body).await
}

/// The ids of the registry's setup pipelines (its copies included).
async fn setup_pipelines(daemon: &TestDaemon) -> Vec<Value> {
    daemon
        .get_json("/pipelines")
        .await
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["id"].as_str().unwrap_or("").starts_with(SETUP))
        .cloned()
        .collect()
}

async fn runs(daemon: &TestDaemon) -> usize {
    daemon.get_json("/runs").await.as_array().unwrap().len()
}

/// The asks of `authorize` about `resource` × `create`, with their Projets.
fn creates(control: &Control, resource: &str) -> Vec<Vec<String>> {
    control
        .seen()
        .iter()
        .filter(|(_, op)| op.resource.to_string() == resource && op.verb.name() == "create")
        .map(|(_, op)| op.projects.clone())
        .collect()
}

#[tokio::test]
async fn the_setup_pipeline_is_imported_when_absent_and_its_run_starts_on_the_branch() {
    let (daemon, control, project) = daemon().await;
    assert!(setup_pipelines(&daemon).await.is_empty());

    let (status, created) = set_up(
        &daemon,
        json!({ "project_id": project, "source_branch": "develop" }),
    )
    .await;
    assert_eq!(status, 201, "{created}");
    let run_id = created["run_id"].as_str().unwrap();

    let imported = setup_pipelines(&daemon).await;
    assert_eq!(imported.len(), 1, "{imported:?}");
    assert_eq!(imported[0]["id"], SETUP);
    assert_eq!(
        imported[0]["validation"],
        json!({ "kind": "none" }),
        "a test pipeline: the route never validates it"
    );

    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    assert_eq!(run["name"], "Set up starter pipelines", "{run}");
    assert_eq!(run["source_branch"], "develop", "{run}");
    assert_eq!(run["project_id"], json!(project), "{run}");
    let pipeline = daemon.get_json(&format!("/runs/{run_id}/pipeline")).await;
    let node = pipeline["pipeline"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["id"] == "setupPdo")
        .unwrap_or_else(|| panic!("{pipeline}"))
        .clone();
    assert_eq!(node["interactive"], true, "{node}");
    assert_eq!(node["skills"][0]["id"], "pdo-starter-pipelines", "{node}");

    // Asked in the Projet, both of them.
    assert_eq!(creates(&control, "pipeline"), vec![vec![project.clone()]]);
    assert!(creates(&control, "run").contains(&vec![project.clone()]));
}

#[tokio::test]
async fn an_edited_setup_pipeline_is_kept_and_launched_as_it_is() {
    let (daemon, control, project) = daemon().await;
    let (status, first) = set_up(&daemon, json!({ "project_id": project })).await;
    assert_eq!(status, 201, "{first}");

    let detail = daemon.get_json(&format!("/pipelines/{SETUP}")).await;
    let edited = "Set up our pipelines, the team's way.";
    let resp = reqwest::Client::new()
        .put(format!("{}/pipelines/{SETUP}", daemon.url()))
        .json(&json!({ "yaml": detail["yaml"], "prompts": { "setupPdo": edited } }))
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success(), "{}", resp.text().await.unwrap());
    let imports = creates(&control, "pipeline").len();

    let (status, second) = set_up(&daemon, json!({ "project_id": project })).await;
    assert_eq!(status, 201, "{second}");
    let run_id = second["run_id"].as_str().unwrap();
    assert_ne!(second["run_id"], first["run_id"]);
    assert_eq!(setup_pipelines(&daemon).await.len(), 1, "one, not two");
    assert_eq!(
        creates(&control, "pipeline").len(),
        imports,
        "nothing imported"
    );
    let kept = daemon.get_json(&format!("/pipelines/{SETUP}")).await;
    assert_eq!(kept["prompts"]["setupPdo"], edited);
    let pipeline = daemon.get_json(&format!("/runs/{run_id}/pipeline")).await;
    assert_eq!(pipeline["prompts"]["setupPdo"], edited, "{pipeline}");
}

#[tokio::test]
async fn a_refusal_in_the_projet_creates_nothing() {
    let (daemon, control, project) = daemon().await;

    control.set(Refusal::parse(&format!("pipeline:create@{project}")).unwrap());
    let (status, body) = set_up(&daemon, json!({ "project_id": project })).await;
    assert_eq!(status, 403, "{body}");
    assert_eq!(body["error"], "operation_refused");
    assert!(setup_pipelines(&daemon).await.is_empty());
    assert_eq!(runs(&daemon).await, 0);

    control.set(Refusal::parse(&format!("run:create@{project}")).unwrap());
    let (status, body) = set_up(&daemon, json!({ "project_id": project })).await;
    assert_eq!(status, 403, "{body}");
    assert_eq!(body["error"], "operation_refused");
    assert!(setup_pipelines(&daemon).await.is_empty(), "not imported");
    assert_eq!(runs(&daemon).await, 0);

    // An unknown Projet, or a body without one: refused before the import.
    control.set(Refusal::Nothing);
    let (status, body) = set_up(&daemon, json!({ "project_id": "prj-nope" })).await;
    assert_eq!(status, 400, "{body}");
    let (status, body) = set_up(&daemon, json!({ "project_id": " " })).await;
    assert_eq!(status, 400, "{body}");
    let (status, body) = set_up(&daemon, json!({ "project": project })).await;
    assert_eq!(status, 400, "{body}");
    assert!(setup_pipelines(&daemon).await.is_empty());
    assert_eq!(runs(&daemon).await, 0);

    // The setup pipeline already there, its import is not asked about.
    let (status, body) = set_up(&daemon, json!({ "project_id": project })).await;
    assert_eq!(status, 201, "{body}");
    control.set(Refusal::parse("pipeline:create").unwrap());
    let (status, body) = set_up(&daemon, json!({ "project_id": project })).await;
    assert_eq!(status, 201, "{body}");
}

#[tokio::test]
async fn the_command_prints_the_run_and_its_link() {
    let (daemon, _control, project) = daemon().await;
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_pdo"));
    cmd.args([
        "starter-pipelines",
        "setup",
        &project,
        "--source-branch",
        "develop",
    ])
    .env("PDO_DAEMON_URL", daemon.url())
    .env("PDO_PUBLIC_URL", "https://pdo.example.net")
    .env_remove("PDO_RUN_ID")
    .env_remove("PDO_NODE_ID");
    let output = tokio::task::spawn_blocking(move || cmd.output().unwrap())
        .await
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let run_id = stdout
        .strip_prefix("Run ")
        .and_then(|rest| rest.split_whitespace().next())
        .unwrap_or_else(|| panic!("{stdout}"));
    assert_eq!(
        stdout.trim(),
        format!("Run {run_id} created: https://pdo.example.net/#/runs/{run_id}")
    );
    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    assert_eq!(run["source_branch"], "develop", "{run}");
}

#[tokio::test]
async fn two_setups_at_once_import_the_setup_pipeline_once() {
    let (daemon, _control, project) = daemon().await;
    let body = json!({ "project_id": project });
    let (first, second) =
        tokio::join!(set_up(&daemon, body.clone()), set_up(&daemon, body.clone()));
    assert_eq!(first.0, 201, "{}", first.1);
    assert_eq!(second.0, 201, "{}", second.1);
    let imported = setup_pipelines(&daemon).await;
    assert_eq!(imported.len(), 1, "{imported:?}");
}
