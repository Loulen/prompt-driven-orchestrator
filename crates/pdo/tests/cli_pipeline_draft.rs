//! Layer 3a — `pdo pipeline draft` through the real binary, against a real
//! daemon (ADR-0088): `show` reads the shared draft a canvas holds, its
//! unsaved change included; `save` writes it, live on the open canvas and
//! signed by the calling Acteur, and freezes no version; a YAML that does not
//! parse is refused with its reason and the draft stays as it was; an Acteur
//! who may not update the pipeline is refused.

use pdo::extension_api::{ResourceKind, Verb};
use serde_json::json;

use crate::cli_operator::pdo;
use crate::common::flow;
use crate::common::TestDaemon;
use crate::pipeline_draft::{worker, worker_index, Client};
use crate::test_extension::{Refusal, TestExtension};

fn seed(repo: &std::path::Path) -> anyhow::Result<()> {
    flow::seed_solo(repo, &[("solo", false)])
}

fn write(dir: &std::path::Path, name: &str, content: &str) -> String {
    let path = dir.join(name);
    std::fs::write(&path, content).unwrap();
    path.display().to_string()
}

#[tokio::test]
async fn the_cli_reads_and_writes_the_shared_draft_live_without_a_version() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let files = tempfile::tempdir().unwrap();
    let file = flow::solo_pipeline_yaml("solo", false);
    let versions_before = daemon.get_json("/pipelines/solo/versions").await["versions"]
        .as_array()
        .unwrap()
        .len();

    // A canvas holds the draft and changes it by hand, unsaved.
    let mut canvas = Client::join(&daemon, "solo", None).await;
    let i = worker_index(&canvas.doc.content());
    canvas
        .edit(|c| c.pipeline["nodes"][i]["name"] = json!("Drafted"))
        .await;
    assert_eq!(canvas.text_of("status").await["changes"], 1);

    // `show` reads the draft, the unsaved change included, and its prompts.
    let shown = pdo(&daemon, &["pipeline", "draft", "show", "solo"]).await;
    let text = shown.ok();
    assert!(text.contains("name: Drafted"), "{text}");
    assert!(
        text.contains("==> prompt worker <==\nDo the work.\n"),
        "{text}"
    );
    let read = pdo(&daemon, &["pipeline", "draft", "show", "solo", "--json"])
        .await
        .json();
    assert_eq!(read["id"], "solo");
    assert_eq!(read["prompts"]["worker"], "Do the work.\n");
    let drafted = read["yaml"].as_str().unwrap().to_string();

    // `save` renames the node: the open canvas hears it, signed, live.
    let renamed = write(
        files.path(),
        "solo.yaml",
        &drafted.replace("name: Drafted", "name: Renamed"),
    );
    let prompt = write(files.path(), "worker.md", "Rename it.\n");
    let saved = pdo(
        &daemon,
        &[
            "pipeline",
            "draft",
            "save",
            "solo",
            &renamed,
            "--prompt",
            &format!("worker={prompt}"),
        ],
    )
    .await;
    assert_eq!(
        saved.ok(),
        "draft of solo saved: name of worker, prompt of worker\n"
    );
    canvas.hear_update().await;
    assert_eq!(worker(&canvas.doc.content())["name"], "Renamed");
    assert_eq!(canvas.doc.content().prompts["worker"], "Rename it.\n");
    let notice = canvas.text_of("notice").await;
    assert_eq!(notice["notice"]["kind"], "assistant");
    assert_eq!(notice["notice"]["actor"]["kind"], "local_operator");

    // No version, no file written.
    let versions = pdo(&daemon, &["pipeline", "versions", "solo", "--json"])
        .await
        .json();
    assert_eq!(
        versions["versions"].as_array().unwrap().len(),
        versions_before
    );
    let path = daemon.repo_root().join(".pdo/pipelines/solo.yaml");
    assert_eq!(std::fs::read_to_string(path).unwrap(), file);

    // A prompt not given stays; the same save again changes nothing.
    let again = pdo(&daemon, &["pipeline", "draft", "save", "solo", &renamed]).await;
    assert_eq!(again.ok(), "draft of solo unchanged\n");

    // A YAML that does not parse: refused with its reason, the draft as it was.
    let broken = write(files.path(), "broken.yaml", "nodes: [\n");
    let refused = pdo(&daemon, &["pipeline", "draft", "save", "solo", &broken]).await;
    assert_eq!(refused.code, Some(1), "{}", refused.stderr);
    assert!(
        refused.stderr.contains("while parsing"),
        "{}",
        refused.stderr
    );
    let after = pdo(&daemon, &["pipeline", "draft", "show", "solo", "--json"])
        .await
        .json();
    assert!(after["yaml"].as_str().unwrap().contains("name: Renamed"));
    assert_eq!(after["prompts"]["worker"], "Rename it.\n");

    // Unknown pipeline: 4.
    let unknown = pdo(&daemon, &["pipeline", "draft", "show", "nope"]).await;
    assert_eq!(unknown.code, Some(4), "{}", unknown.stderr);
}

/// Same rights as the editor: an Acteur who may not update the pipeline
/// reads its draft but does not write it.
#[tokio::test]
async fn an_acteur_who_may_not_update_the_pipeline_cannot_save_its_draft() {
    let (extension, _) = TestExtension::new(Refusal::Only(ResourceKind::Pipeline, Verb::Update));
    let daemon = TestDaemon::spawn_with_extensions(seed, extension.boxed())
        .await
        .unwrap();
    let files = tempfile::tempdir().unwrap();
    let shown = pdo(&daemon, &["pipeline", "draft", "show", "solo"]).await;
    assert!(shown.ok().contains("name: Worker"));
    let yaml = flow::solo_pipeline_yaml("solo", false).replace("name: Worker", "name: Vandal");
    let file = write(files.path(), "solo.yaml", &yaml);
    let refused = pdo(&daemon, &["pipeline", "draft", "save", "solo", &file]).await;
    assert_eq!(refused.code, Some(1), "{}", refused.stderr);
    let after = pdo(&daemon, &["pipeline", "draft", "show", "solo"]).await;
    assert!(after.ok().contains("name: Worker"));
}

/// A file that does not parse has no draft: `save` writes no version in its
/// place, it says so.
#[tokio::test]
async fn a_file_that_does_not_parse_has_no_draft_to_save_into() {
    let daemon = TestDaemon::spawn(|repo| flow::write_pipeline(repo, "solo", "nodes: [\n"))
        .await
        .unwrap();
    let files = tempfile::tempdir().unwrap();
    let shown = pdo(&daemon, &["pipeline", "draft", "show", "solo"]).await;
    assert!(shown.ok().starts_with("nodes: [\n"), "{}", shown.stdout);
    let yaml = write(
        files.path(),
        "solo.yaml",
        &flow::solo_pipeline_yaml("solo", false),
    );
    let refused = pdo(&daemon, &["pipeline", "draft", "save", "solo", &yaml]).await;
    assert_eq!(refused.code, Some(1), "{}", refused.stderr);
    assert!(
        refused.stderr.contains("pdo pipeline save"),
        "{}",
        refused.stderr
    );
    let path = daemon.repo_root().join(".pdo/pipelines/solo.yaml");
    assert_eq!(std::fs::read_to_string(path).unwrap(), "nodes: [\n");
}

/// The routes the commands call: the draft as `{id, yaml, prompts}`, a write
/// answered with the fields it changed.
#[tokio::test]
async fn the_draft_content_routes_read_and_write_the_draft() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let client = reqwest::Client::new();
    let read: serde_json::Value = client
        .get(format!("{}/pipelines/solo/draft/content", daemon.url()))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(read["prompts"]["worker"], "Do the work.\n");
    let yaml = read["yaml"]
        .as_str()
        .unwrap()
        .replace("name: Worker", "name: Http");
    let written = client
        .put(format!("{}/pipelines/solo/draft/content", daemon.url()))
        .json(&json!({ "yaml": yaml }))
        .send()
        .await
        .unwrap();
    assert_eq!(written.status(), 200);
    let written: serde_json::Value = written.json().await.unwrap();
    assert_eq!(written["fields"], json!(["name of worker"]));
}
