//! Layer 3a — the seeded skill over HTTP (#722, spec #719, ADR-0064).
//!
//! A **real daemon** over a tempdir: the seed runs at startup, so every
//! assertion is an HTTP response of the bank surface — the skill is present in
//! the « PDO » folder, locked against edit and delete — or a file on disk. The
//! re-seed on a content change is a unit-level concern (`skill_seed.rs`): the
//! built-in content cannot change inside a test binary.

use crate::common::TestDaemon;
use reqwest::StatusCode;

const SEEDED_ID: &str = "pdo-orchestrate";
const INTERACTIVE_ID: &str = "pdo-interactive";

async fn get_json(daemon: &TestDaemon, path: &str) -> serde_json::Value {
    reqwest::get(format!("{}{path}", daemon.url()))
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

async fn put(daemon: &TestDaemon, path: &str, body: serde_json::Value) -> reqwest::Response {
    reqwest::Client::new()
        .put(format!("{}{path}", daemon.url()))
        .json(&body)
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn startup_seeds_the_skill_in_the_pdo_folder_and_flags_it_locked() {
    let daemon = TestDaemon::spawn(|_| Ok(())).await.unwrap();
    let bank = get_json(&daemon, "/settings/skills").await;
    let folders = bank["folders"].as_array().unwrap();
    assert_eq!(folders.len(), 1, "{bank}");
    assert_eq!(folders[0]["id"], "skf-pdo");
    assert_eq!(folders[0]["name"], "PDO");

    // #588 / ADR-0069: one seeded skill per node toggle, `pdo-components`,
    // `pdo-starter-pipelines` and `pipeline-doctor` (CORE-534), all locked.
    let skills = bank["skills"].as_array().unwrap();
    assert_eq!(skills.len(), 5, "{bank}");
    let orchestrate = skills
        .iter()
        .find(|s| s["id"] == SEEDED_ID)
        .expect("pdo-orchestrate");
    assert_eq!(orchestrate["name"], "pdo-orchestrate");
    assert_eq!(orchestrate["folder_id"], "skf-pdo");
    assert_eq!(orchestrate["locked"], true);
    let interactive = skills
        .iter()
        .find(|s| s["id"] == INTERACTIVE_ID)
        .expect("pdo-interactive");
    assert_eq!(interactive["name"], "pdo-interactive");
    assert_eq!(interactive["folder_id"], "skf-pdo");
    assert_eq!(interactive["locked"], true);
    // CORE-467: the components skill, locked like the others, short.
    let components = skills
        .iter()
        .find(|s| s["id"] == "pdo-components")
        .expect("pdo-components");
    assert_eq!(components["folder_id"], "skf-pdo");
    assert_eq!(components["locked"], true);
    let components_detail = get_json(&daemon, "/settings/skills/pdo-components").await;
    assert_eq!(components_detail["frontmatter"]["skill_version"], 3);
    assert!(components_detail["content"]
        .as_str()
        .unwrap()
        .contains("```openui"));
    let interactive_detail = get_json(&daemon, &format!("/settings/skills/{INTERACTIVE_ID}")).await;
    // v2: the banner is a notification, the message is written in the
    // conversation.
    assert_eq!(interactive_detail["frontmatter"]["skill_version"], 7);
    let interactive_content = interactive_detail["content"].as_str().unwrap();
    assert!(interactive_content.contains("pdo wait-user"));
    assert!(interactive_content.contains("The banner is a notification, not the message"));

    // CORE-520: the starter pipelines skill, locked, its five templates as
    // reference files.
    let starter = skills
        .iter()
        .find(|s| s["id"] == "pdo-starter-pipelines")
        .expect("pdo-starter-pipelines");
    assert_eq!(starter["folder_id"], "skf-pdo");
    assert_eq!(starter["locked"], true);
    let starter_detail = get_json(&daemon, "/settings/skills/pdo-starter-pipelines").await;
    assert_eq!(starter_detail["frontmatter"]["skill_version"], 3);
    let mut files: Vec<&str> = starter_detail["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap())
        .collect();
    files.sort();
    assert_eq!(
        files,
        [
            "templates/grill-orchestrate.yaml",
            "templates/implement-loop.yaml",
            "templates/pr-review.yaml",
            "templates/simple-bugfix.yaml",
            "templates/simple-conversation.yaml",
        ],
        "{starter_detail}"
    );
    let template = daemon
        .repo_root()
        .join(".pdo/skills/pdo-starter-pipelines/templates/implement-loop.yaml");
    assert!(template.is_file(), "{template:?}");

    // The detail answers like any skill: content, frontmatter with its
    // `skill_version`, the body the harness will read.
    let detail = get_json(&daemon, &format!("/settings/skills/{SEEDED_ID}")).await;
    assert_eq!(detail["name"], "pdo-orchestrate");
    assert_eq!(detail["locked"], true);
    // v4: `pdo run wait` without a timeout, in the background, and
    // `pdo run status` to read a run's state; v5 (CORE-558): a daemon lost
    // mid-wait is ridden out.
    assert_eq!(detail["frontmatter"]["skill_version"], 5);
    assert!(detail["content"]
        .as_str()
        .unwrap()
        .contains("Orchestrating with PDO"));
    // On disk, under the id-keyed folder like any skill.
    let on_disk = daemon
        .repo_root()
        .join(".pdo/skills")
        .join(SEEDED_ID)
        .join("SKILL.md");
    assert!(on_disk.is_file(), "{on_disk:?}");

    // CORE-534: `pipeline-doctor`, locked in « PDO », lands with its references.
    let doctor = skills
        .iter()
        .find(|s| s["id"] == "pipeline-doctor")
        .expect("pipeline-doctor");
    assert_eq!(doctor["folder_id"], "skf-pdo");
    assert_eq!(doctor["locked"], true);
    // CORE-623: v3, an exhausted bounded loop is the human's signal.
    let doctor_detail = get_json(&daemon, "/settings/skills/pipeline-doctor").await;
    assert_eq!(doctor_detail["frontmatter"]["skill_version"], 3);
    let doctor_dir = daemon.repo_root().join(".pdo/skills/pipeline-doctor");
    assert!(doctor_dir.join("SKILL.md").is_file());
    for reference in ["editing-the-draft.md", "pipeline-yaml.md"] {
        assert!(
            doctor_dir.join("references").join(reference).is_file(),
            "{reference}"
        );
    }
}

#[tokio::test]
async fn the_components_skill_is_locked_against_edit() {
    let daemon = TestDaemon::spawn(|_| Ok(())).await.unwrap();
    let resp = put(
        &daemon,
        "/settings/skills/pdo-components",
        serde_json::json!({ "name": "mine-now" }),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["code"], "locked");
}

#[tokio::test]
async fn editing_and_deleting_are_refused_with_a_clear_message() {
    let daemon = TestDaemon::spawn(|_| Ok(())).await.unwrap();
    let skill_md_on_disk = daemon
        .repo_root()
        .join(".pdo/skills")
        .join(SEEDED_ID)
        .join("SKILL.md");
    let before = std::fs::read_to_string(&skill_md_on_disk).unwrap();

    // Rename (PUT /settings/skills/{id}).
    let resp = put(
        &daemon,
        &format!("/settings/skills/{SEEDED_ID}"),
        serde_json::json!({ "name": "mine-now" }),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["code"], "locked");
    assert!(body["error"].as_str().unwrap().contains("managed by PDO"));

    // Move to a folder — the same PUT.
    let resp = put(
        &daemon,
        &format!("/settings/skills/{SEEDED_ID}"),
        serde_json::json!({ "folder_id": serde_json::Value::Null }),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    // Overwrite the SKILL.md text (the editor's save).
    let resp = reqwest::Client::new()
        .put(format!(
            "{}/settings/skills/{SEEDED_ID}/files/SKILL.md",
            daemon.url()
        ))
        .body("---\nname: pdo-orchestrate\ndescription: hijacked\n---\n\nmine\n")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["code"], "locked");

    // Delete the skill.
    let resp = reqwest::Client::new()
        .delete(format!("{}/settings/skills/{SEEDED_ID}", daemon.url()))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["code"], "locked");

    // Nothing moved: the content on disk is untouched, the row still answers.
    assert_eq!(std::fs::read_to_string(&skill_md_on_disk).unwrap(), before);
    let detail = get_json(&daemon, &format!("/settings/skills/{SEEDED_ID}")).await;
    assert_eq!(detail["name"], "pdo-orchestrate");
}

#[tokio::test]
async fn other_skills_stay_fully_editable_next_to_the_seed() {
    let daemon = TestDaemon::spawn(|_| Ok(())).await.unwrap();
    let valid =
        "---\nname: tdd\ndescription: Test-driven development.\n---\n\n# TDD\n\nRed, green.\n";
    let resp = reqwest::Client::new()
        .post(format!("{}/settings/skills", daemon.url()))
        .json(&serde_json::json!({ "content": valid }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let skill: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(skill["locked"], false);

    let id = skill["id"].as_str().unwrap();
    let resp = reqwest::Client::new()
        .delete(format!("{}/settings/skills/{id}", daemon.url()))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn a_wiped_bank_folder_is_reseeded_by_the_next_start() {
    // Two daemons boot in turn over ONE tempdir (`serve_with_config` directly,
    // the same idiom as `skill_bank.rs`'s restart test): the first seeds, the
    // skill's folder is erased on disk, the second re-seeds it at startup.
    use pdo::{serve_with_config, DaemonConfig};
    use std::net::SocketAddr;

    let tempdir = tempfile::tempdir().unwrap();
    let config = || DaemonConfig {
        tmux_cmd_override: Some("exec sleep 600".to_string()),
        panic_on_trigger_name: None,
        panic_on_stale_sweep: false,
        panic_on_spawn: false,
        service_health_override: None,
        docker_cmd_override: None,
        sandbox_home_override: None,
        sandbox_pdo_bin: None,
        price_source_url: None,
        price_refresh_at_boot: false,
        update_source_url: None,
        core_source_url: None,
        release_channel: None,
        brand: pdo::Brand::Pdo,
        run_update_check_loop: false,
        update_executor_override: None,
        install_method_override: None,
        supervision_override: None,
        relaunch_command: None,
        update_seams: Default::default(),
        allowed_ws_origins: Vec::new(),
        default_sources: Vec::new(),
        default_sources_override: None,
        run_trigger_scheduler_loop: false,
        nested_daemon: true,
        router_layer: Some(pdo::composed_router_layer(None)),
        extension_host: Default::default(),
    };

    let first = serve_with_config(
        SocketAddr::from(([127, 0, 0, 1], 0)),
        tempdir.path().to_path_buf(),
        config(),
    )
    .await
    .unwrap();
    let skill_dir = tempdir.path().join(".pdo/skills").join(SEEDED_ID);
    assert!(skill_dir.join("SKILL.md").is_file());
    first.task.abort();

    // The bank is corrupted on disk: the whole skill folder is gone.
    std::fs::remove_dir_all(&skill_dir).unwrap();

    let second = serve_with_config(
        SocketAddr::from(([127, 0, 0, 1], 0)),
        tempdir.path().to_path_buf(),
        config(),
    )
    .await
    .unwrap();
    let url = format!("http://{}", second.addr);
    let detail: serde_json::Value = reqwest::get(format!("{url}/settings/skills/{SEEDED_ID}"))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(detail["name"], "pdo-orchestrate");
    assert!(detail["content"]
        .as_str()
        .unwrap()
        .contains("Orchestrating with PDO"));
    assert!(skill_dir.join("SKILL.md").is_file());
    second.task.abort();
}
