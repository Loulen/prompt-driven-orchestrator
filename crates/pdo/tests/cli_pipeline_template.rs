//! Layer 3a — the Modèle d'interface of an interactive node and its Consigne
//! du modèle, over HTTP and through `pdo pipeline template`, against a real
//! daemon: uploaded and refused with a reason, set, read back byte for byte,
//! prompted, carried by the export and the import, removed.

use crate::cli_operator::pdo;
use crate::common::flow::seed_solo;
use crate::common::TestDaemon;

fn seed(repo: &std::path::Path) -> anyhow::Result<()> {
    seed_solo(repo, &[("solo", true), ("quiet", false)])
}

fn grilling() -> String {
    std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/interface-templates/grilling.html"
    ))
    .unwrap()
}

#[tokio::test]
async fn a_template_is_uploaded_by_content_and_a_wrong_file_is_refused_with_its_reason() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let client = reqwest::Client::new();
    let html = grilling();

    let uploaded = client
        .post(format!(
            "{}/pipelines/solo/templates?file=grilling.html",
            daemon.url()
        ))
        .body(html.clone())
        .send()
        .await
        .unwrap();
    assert_eq!(uploaded.status(), 201);
    let field: serde_json::Value = uploaded.json().await.unwrap();
    assert_eq!(field["file"], "grilling.html");
    assert_eq!(field["size"], html.len());
    let sha = field["sha256"].as_str().unwrap().to_string();

    let download = client
        .get(format!("{}/pipelines/solo/templates/{sha}", daemon.url()))
        .send()
        .await
        .unwrap();
    assert_eq!(download.status(), 200);
    assert_eq!(
        download.headers()["content-disposition"],
        "attachment",
        "never rendered at PDO's origin"
    );
    assert_eq!(download.text().await.unwrap(), html);

    let refused = client
        .post(format!(
            "{}/pipelines/solo/templates?file=notes.md",
            daemon.url()
        ))
        .body("# notes")
        .send()
        .await
        .unwrap();
    assert_eq!(refused.status(), 422);
    let body: serde_json::Value = refused.json().await.unwrap();
    assert_eq!(body["error"], "template_not_html");
    assert_eq!(body["message"], "notes.md is not an HTML file.");
    let missing = client
        .get(format!(
            "{}/pipelines/solo/templates/{}",
            daemon.url(),
            "0".repeat(64)
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(missing.status(), 404);
}

#[tokio::test]
async fn the_cli_sets_prompts_reads_exports_and_removes_a_template() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let files = tempfile::tempdir().unwrap();
    let html = grilling();
    let source = files.path().join("grilling.html");
    std::fs::write(&source, &html).unwrap();
    let source = source.display().to_string();

    let set = pdo(
        &daemon,
        &["pipeline", "template", "set", "solo", "worker", &source],
    )
    .await;
    assert_eq!(set.ok(), "solo: template of worker set\n");
    let prompted = pdo(
        &daemon,
        &[
            "pipeline",
            "template",
            "prompt",
            "solo",
            "worker",
            "Fill the data block.",
        ],
    )
    .await;
    assert_eq!(
        prompted.ok(),
        "solo: template usage prompt of worker written\n"
    );
    let yaml = daemon.get_json("/pipelines/solo").await["yaml"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(yaml.contains("interface_template:"), "{yaml}");

    let shown = pdo(&daemon, &["pipeline", "template", "show", "solo", "worker"]).await;
    let text = shown.ok();
    assert!(
        text.starts_with(&format!("grilling.html\t{} bytes\tsha256 ", html.len())),
        "{text}"
    );
    assert!(
        text.ends_with("Template usage prompt:\nFill the data block.\n"),
        "{text}"
    );
    let copy = files.path().join("copy.html").display().to_string();
    pdo(
        &daemon,
        &[
            "pipeline", "template", "show", "solo", "worker", "-o", &copy,
        ],
    )
    .await
    .ok();
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), html, "identical");

    // The export carries it; the import brings back the same file and prompt.
    let document = files.path().join("solo.pdo.yaml").display().to_string();
    pdo(&daemon, &["pipeline", "export", "solo", "-o", &document])
        .await
        .ok();
    let imported = pdo(&daemon, &["pipeline", "import", &document, "--json"])
        .await
        .json();
    let imported_id = imported["id"].as_str().unwrap().to_string();
    assert_ne!(imported_id, "solo");
    let shown_there = pdo(
        &daemon,
        &[
            "pipeline",
            "template",
            "show",
            &imported_id,
            "worker",
            "--json",
        ],
    )
    .await
    .json();
    let shown_here = pdo(
        &daemon,
        &["pipeline", "template", "show", "solo", "worker", "--json"],
    )
    .await
    .json();
    assert_eq!(shown_there, shown_here);
    assert_eq!(shown_there["prompt"], "Fill the data block.");

    // Cleared, then removed.
    let cleared = pdo(
        &daemon,
        &[
            "pipeline", "template", "prompt", "solo", "worker", "--clear",
        ],
    )
    .await;
    assert_eq!(
        cleared.ok(),
        "solo: template usage prompt of worker cleared\n"
    );
    let json = pdo(
        &daemon,
        &["pipeline", "template", "show", "solo", "worker", "--json"],
    )
    .await
    .json();
    assert!(json.get("prompt").is_none(), "{json}");
    let removed = pdo(
        &daemon,
        &["pipeline", "template", "remove", "solo", "worker"],
    )
    .await;
    assert_eq!(removed.ok(), "solo: template of worker removed\n");
    let gone = pdo(&daemon, &["pipeline", "template", "show", "solo", "worker"]).await;
    assert_eq!(gone.code, Some(1), "{}", gone.stderr);
}

#[tokio::test]
async fn the_cli_refuses_a_template_on_a_node_that_is_not_interactive() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let files = tempfile::tempdir().unwrap();
    let source = files.path().join("grilling.html");
    std::fs::write(&source, grilling()).unwrap();
    let source = source.display().to_string();
    let refused = pdo(
        &daemon,
        &["pipeline", "template", "set", "quiet", "worker", &source],
    )
    .await;
    assert_eq!(refused.code, Some(1), "{}", refused.stderr);
    assert!(
        refused.stderr.contains("not interactive"),
        "{}",
        refused.stderr
    );
    let not_html = files.path().join("notes.md");
    std::fs::write(&not_html, "# notes").unwrap();
    let refused = pdo(
        &daemon,
        &[
            "pipeline",
            "template",
            "set",
            "solo",
            "worker",
            &not_html.display().to_string(),
        ],
    )
    .await;
    assert_eq!(refused.code, Some(1), "{}", refused.stderr);
    assert!(
        refused.stderr.contains("notes.md is not an HTML file."),
        "{}",
        refused.stderr
    );
}
