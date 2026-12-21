//! The Modèle d'interface of an interactive node and its Consigne du modèle:
//! uploaded under its content address, refused with a reason, carried by the
//! versions, a restore, a duplicate, a kept version, the export and the import.

use std::collections::HashMap;

use pdo_kernel::{Operation, ResourceKind, Verb};
use pdo_pipeline::application::ports::PipelineRegistry;
use pdo_pipeline::application::PipelineError;
use pdo_pipeline::domain::draft::DraftContent;
use pdo_pipeline::domain::pipeline::{parse_pipeline, template_sha256, InterfaceTemplate};
use pdo_pipeline::domain::version::SaveAs;

use crate::fakes::*;

/// The grilling example of the repository's fixtures.
fn grilling() -> String {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/interface-templates/grilling.html"
    );
    std::fs::read_to_string(path).unwrap()
}

/// `pipeline_with_worker(name)` with `worker` interactive and carrying
/// `template`.
fn with_template(name: &str, template: &InterfaceTemplate) -> String {
    let field = serde_yaml::to_string(template).unwrap();
    let field: String = field.lines().map(|l| format!("\n      {l}")).collect();
    pipeline_with_worker(name).replace(
        "    type: agent\n",
        &format!("    type: agent\n    interactive: true\n    interface_template:{field}\n"),
    )
}

fn template_of(yaml: &str) -> Option<InterfaceTemplate> {
    let pipeline = parse_pipeline(yaml).unwrap().pipeline;
    let worker = pipeline.nodes.into_iter().find(|n| n.id == "worker")?;
    worker.interface_template
}

/// `flow` with its worker carrying the grilling template and `prompt`.
fn world_with_grilling(prompt: &str) -> (World, InterfaceTemplate) {
    let world = World::new();
    world.registry.put("flow", &pipeline_with_worker("flow"));
    let uploaded = world
        .pipelines
        .put_interface_template(&operator(), "flow", "grilling.html", grilling().as_bytes())
        .unwrap();
    let template = InterfaceTemplate {
        prompt: Some(prompt.into()),
        ..uploaded
    };
    world
        .registry
        .write("flow", &with_template("flow", &template))
        .unwrap();
    (world, template)
}

#[test]
fn the_grilling_fixture_is_a_template_that_cites_no_ticket() {
    let html = grilling();
    let world = World::new();
    world.registry.put("flow", &pipeline_with_worker("flow"));
    let uploaded = world
        .pipelines
        .put_interface_template(&operator(), "flow", "grilling.html", html.as_bytes())
        .unwrap();
    assert_eq!(uploaded.file, "grilling.html");
    assert_eq!(uploaded.sha256, template_sha256(html.as_bytes()));
    assert_eq!(uploaded.size, html.len() as u64);
    assert_eq!(uploaded.prompt, None);
    let read = world
        .pipelines
        .interface_template(&operator(), "flow", &uploaded.sha256)
        .unwrap();
    assert_eq!(read, html, "given back byte for byte");
    let cites_a_ticket = html
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .any(|word| {
            word.split_once('-').is_some_and(|(prefix, number)| {
                prefix.len() >= 2
                    && prefix.chars().all(|c| c.is_ascii_uppercase())
                    && !number.is_empty()
                    && number.chars().all(|c| c.is_ascii_digit())
            })
        });
    assert!(!cites_a_ticket, "the fixture names a ticket");
}

#[test]
fn an_upload_that_is_not_html_or_too_large_is_refused_and_nothing_is_kept() {
    let world = World::new();
    world.registry.put("flow", &pipeline_with_worker("flow"));
    let refused = world
        .pipelines
        .put_interface_template(&operator(), "flow", "notes.md", b"# notes")
        .unwrap_err();
    let PipelineError::Template(refusal) = refused else {
        panic!("{refused:?}")
    };
    assert_eq!(refusal.message(), "notes.md is not an HTML file.");
    let big = format!("<html>{}</html>", "x".repeat(1024 * 1024));
    let too_large = world
        .pipelines
        .put_interface_template(&operator(), "flow", "big.html", big.as_bytes())
        .unwrap_err();
    assert!(matches!(too_large, PipelineError::Template(_)));
    assert!(world.registry.get("flow").unwrap().templates.is_empty());
}

#[test]
fn an_upload_is_an_update_of_the_pipeline_and_a_refusal_keeps_nothing() {
    let world = World::refusing("read only");
    world.registry.put("flow", &pipeline_with_worker("flow"));
    let refused = world
        .pipelines
        .put_interface_template(&operator(), "flow", "g.html", grilling().as_bytes())
        .unwrap_err();
    assert!(matches!(refused, PipelineError::Denied(_)), "{refused:?}");
    assert!(world.registry.get("flow").unwrap().templates.is_empty());
    assert_eq!(
        world.host.asked()[0],
        Operation::new(ResourceKind::Pipeline, Verb::Update).on("flow")
    );
    let missing = World::new()
        .pipelines
        .put_interface_template(&operator(), "nope", "g.html", grilling().as_bytes())
        .unwrap_err();
    assert!(matches!(missing, PipelineError::NotFound), "{missing:?}");
}

#[test]
fn a_template_the_pipeline_does_not_keep_is_not_found() {
    let (world, _) = world_with_grilling("Fill it.");
    let unknown = world
        .pipelines
        .interface_template(&operator(), "flow", &"0".repeat(64))
        .unwrap_err();
    assert!(matches!(unknown, PipelineError::TemplateNotFound));
    let not_a_name = world
        .pipelines
        .interface_template(&operator(), "flow", "../flow.yaml")
        .unwrap_err();
    assert!(matches!(not_a_name, PipelineError::BadRequest(_)));
}

#[test]
fn a_duplicate_carries_the_template_and_its_prompt() {
    let (world, template) = world_with_grilling("Fill the data block.");
    let copy = world.pipelines.duplicate(&operator(), "flow").unwrap();
    let entry = world.registry.get(&copy.id).unwrap();
    assert_eq!(template_of(&entry.yaml), Some(template.clone()));
    assert_eq!(entry.templates[&template.sha256], grilling());
}

#[test]
fn the_export_carries_the_template_and_the_import_brings_it_back() {
    let (world, template) = world_with_grilling("Fill the data block.");
    let document = world.pipelines.export_document("flow").unwrap();
    assert!(document.contains("templates:"), "{document}");

    let other = World::new();
    other.registry.put("flow", &pipeline_yaml("flow"));
    let imported = block(other.pipelines.import_document(&operator(), &document, &[]));
    assert_eq!(imported.id, "flow-2");
    assert_eq!(imported.warnings, Vec::<String>::new());
    let entry = other.registry.get("flow-2").unwrap();
    assert_eq!(template_of(&entry.yaml), Some(template.clone()));
    assert_eq!(entry.templates[&template.sha256], grilling());
    assert_eq!(
        other
            .pipelines
            .export_document("flow-2")
            .unwrap()
            .replace("name: flow (2)\n", "name: flow\n"),
        document,
        "the round trip loses nothing"
    );
}

#[test]
fn an_import_drops_a_template_its_document_does_not_carry_and_refuses_a_forged_one() {
    let (world, template) = world_with_grilling("Fill it.");
    let document = world.pipelines.export_document("flow").unwrap();
    let html_at = document.find("templates:").unwrap();
    let without = &document[..html_at];
    let other = World::new();
    let imported = block(other.pipelines.import_document(&operator(), without, &[]));
    assert_eq!(
        template_of(&other.registry.get(&imported.id).unwrap().yaml),
        None
    );
    assert_eq!(imported.warnings.len(), 1, "{:?}", imported.warnings);
    assert!(imported.warnings[0].contains("grilling.html is not in the document"));

    let forged = document.replace("Readers export", "Readers forge");
    assert_ne!(forged, document);
    let fresh = World::new();
    let actor = operator();
    let refused = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(fresh.pipelines.import_document(&actor, &forged, &[]))
        .unwrap_err();
    let PipelineError::BadRequest(reason) = refused else {
        panic!("{refused:?}")
    };
    assert!(reason.contains(&template.sha256), "{reason}");
}

#[tokio::test]
async fn a_restored_version_brings_back_the_template_it_named() {
    let (world, first) = world_with_grilling("First prompt.");
    world.pipelines.versions("flow").await.unwrap();
    let second = world
        .pipelines
        .put_interface_template(
            &operator(),
            "flow",
            "other.html",
            b"<!doctype html><p>other</p>",
        )
        .unwrap();
    world
        .pipelines
        .save_draft(
            &operator(),
            "flow",
            &with_template("flow", &second),
            &HashMap::new(),
            &DraftContent::default(),
            &SaveAs::new_version(),
        )
        .await
        .unwrap();
    assert_eq!(
        template_of(&world.registry.get("flow").unwrap().yaml),
        Some(second)
    );

    world
        .pipelines
        .restore_version(&operator(), "flow", 1)
        .await
        .unwrap();
    let entry = world.registry.get("flow").unwrap();
    assert_eq!(template_of(&entry.yaml), Some(first.clone()));
    assert_eq!(
        world
            .pipelines
            .interface_template(&operator(), "flow", &first.sha256)
            .unwrap(),
        grilling()
    );
}

#[tokio::test]
async fn a_kept_version_takes_its_template_along() {
    let (world, template) = world_with_grilling("Kept.");
    world.pipelines.versions("flow").await.unwrap();
    let saved = world
        .pipelines
        .save_draft(
            &operator(),
            "flow",
            &pipeline_with_worker("flow"),
            &HashMap::new(),
            &DraftContent::default(),
            &SaveAs {
                keep_old: true,
                new_version: false,
                ..SaveAs::new_version()
            },
        )
        .await
        .unwrap();
    let kept = world.registry.get(&saved.kept.unwrap().id).unwrap();
    assert_eq!(template_of(&kept.yaml), Some(template.clone()));
    assert_eq!(kept.templates[&template.sha256], grilling());
}

fn block<F: std::future::Future<Output = Result<T, PipelineError>>, T>(f: F) -> T {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(f)
        .unwrap()
}
