//! The interface template a pipeline attaches to a node.

use pretty_assertions::{assert_eq, assert_str_eq};

use super::*;

/// A template goes to an interactive agent only, its name kept in the folder of its lap.
#[test]
fn only_an_interactive_agent_gets_its_interface_template() {
    let none = Variables::new();
    let graph = |fields: &str, usage: &str, page: &[u8]| {
        let sha = template_sha256(page);
        parsed(&format!(
            r#"node {{"id": "work", {fields}, "interface_template": {{"file": "..", "sha256": "{sha}", "size": 6{usage}}}}}"#
        ))
    };
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("pipeline.yaml");
    let stored = |page| template_path_beside(&file, &template_sha256(page)).unwrap();
    let artifacts = dir.path().join("artifacts");
    let delivered = |pipeline: &PipelineDef, iter| {
        let context = AugmentContext {
            artifacts_dir: &artifacts,
            iter,
            ..alone(pipeline, "work", &none)
        };
        let prompt = build_full_prompt(&context, "Do it.");
        (deliver_interface_template(&file, &context), prompt)
    };
    let interactive = graph(r#""interactive": true"#, r#", "prompt": " \n""#, PAGE);
    let (missing, _) = delivered(&interactive, 1);
    let missing = format!("{:#}", missing.unwrap_err());
    let expected = "interface template .. of node 'work' not delivered from ";
    assert!(missing.starts_with(expected), "{missing}");

    // Changed between two laps: the next one gets the new page, the last one keeps its own.
    const NEW: &[u8] = b"Q2\n";
    std::fs::create_dir_all(stored(PAGE).parent().unwrap()).unwrap();
    std::fs::write(stored(PAGE), PAGE).unwrap();
    std::fs::write(stored(NEW), NEW).unwrap();
    let no_usage = graph(r#""interactive": true"#, "", NEW);
    let folder = artifacts.join("_interface-templates/work");
    let page = |iter| folder.join(format!("iter-{iter}/template.html"));
    for (template, iter) in [(&interactive, 2), (&no_usage, 3)] {
        let (delivered_at, prompt) = delivered(template, iter);
        let at = page(iter);
        assert_eq!(delivered_at.unwrap(), Some(at.clone()));
        assert!(prompt.contains(&format!("`{}`", at.display())), "{prompt}");
        assert!(prompt.ends_with("---\n\nDo it.\n\n---\n\n/pdo-interactive\n"));
    }
    assert_eq!(
        [2, 3].map(|iter| std::fs::read(page(iter)).unwrap()),
        [PAGE, NEW]
    );

    // It was interactive once, or is a script: the prompt of its template stays out too.
    let asks = r#", "prompt": "Read the page first.""#;
    let mut script = graph(r#""interactive": true"#, asks, PAGE);
    script.nodes.iter_mut().for_each(|n| {
        n.node_type = pdo_pipeline::domain::pipeline::NodeType::Script;
    });
    let without = parsed(r#"node {"id": "work", "interactive": true}"#);
    let quiet = graph(r#""interactive": false"#, asks, PAGE);
    for quiet in [quiet, script, without] {
        let (delivered_at, prompt) = delivered(&quiet, 4);
        assert_eq!(delivered_at.unwrap(), None);
        assert!(!page(4).parent().unwrap().exists());
        assert!(!prompt.contains("Interface template"), "{prompt}");
        let mut plain = quiet.clone();
        let nodes = plain.nodes.iter_mut();
        nodes.for_each(|n| n.interface_template = None);
        assert_str_eq!(prompt, delivered(&plain, 4).1);
    }
}
