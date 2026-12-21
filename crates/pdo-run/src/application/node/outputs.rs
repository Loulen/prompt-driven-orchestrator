//! What a node declared it would write, checked against the blackboard.

use std::collections::HashMap;
use std::path::Path;

use crate::domain::blackboard;
use pdo_pipeline::domain::pipeline::{self, FrontmatterFieldDecl, PipelineDef, Port, PortType};

/// The images of `dir`, an image kept on the Runner counted by its note.
fn count_image_files(dir: &Path) -> usize {
    count_files(dir, image_or_its_note)
}

/// Whether `file` is written: on this disk, or kept on the provided Runner
/// that wrote it, too large to cross its link, with the note that says so
/// here in its place (CORE-504, ADR-0114 §29).
pub(crate) fn written(file: &Path) -> bool {
    file.exists() || blackboard::note_path_of(file).is_file()
}

/// Whether `path` is an image, or the note of an image kept on the Runner:
/// what an `image` / `image_list` port holds. A note beside its own file is
/// stale (a later, smaller write of it) and counts for nothing.
pub(crate) fn image_or_its_note(path: &Path) -> bool {
    match blackboard::noted_file(path) {
        Some(file) => !file.exists() && pipeline::is_image_file(&file),
        None => pipeline::is_image_file(path),
    }
}

/// The regular files of `dir` that `keep` accepts; a missing folder has none.
fn count_files(dir: &Path, keep: impl Fn(&Path) -> bool) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .filter_map(Result::ok)
        .filter(|e| e.file_type().ok().is_some_and(|ft| ft.is_file()) && keep(&e.path()))
        .count()
}

/// Whether the output `port` of `node_id` at `iter` has nothing on the
/// blackboard: the one rule of a missing output, shared by the completion guard
/// ([`validate`]) and the node's I/O read (`missing` on each output port).
/// markdown and html: the file; image, image_list and files: at least one file
/// of the port folder. A file that predates the iteration counts as present,
/// and so does one that stayed on the provided Runner that wrote it, too large
/// to cross its link: its note stands in its place (CORE-504, ADR-0114 §29),
/// and the Run's next nodes, on the same Runner, read the file itself.
/// The frontmatter is not part of it.
pub fn output_missing(port: &Port, node_id: &str, iter: i64, artifacts_dir: &Path) -> bool {
    match port.port_type {
        PortType::Image | PortType::ImageList => {
            let port_dir =
                crate::domain::blackboard::port_dir(artifacts_dir, node_id, iter, &port.name);
            count_image_files(&port_dir) == 0
        }
        // One file or more, of any format.
        PortType::Files => {
            let port_dir =
                crate::domain::blackboard::port_dir(artifacts_dir, node_id, iter, &port.name);
            count_files(&port_dir, |_| true) == 0
        }
        PortType::Markdown => !written(&crate::domain::blackboard::artifact_path(
            artifacts_dir,
            node_id,
            iter,
            &port.name,
        )),
        // Existence of `output.html` only: an empty/broken page is the human
        // reviewer's call, not ours.
        PortType::Html => !written(&crate::domain::blackboard::artifact_path_html(
            artifacts_dir,
            node_id,
            iter,
            &port.name,
        )),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldViolation {
    pub port: String,
    pub field: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidationError {
    MissingOutputs(Vec<String>),
    FrontmatterMismatch(Vec<FieldViolation>),
}

/// Why an `image` port holding `count` images is refused, naming the notes
/// among them: an image kept on the Runner counts, through its note.
fn image_count_reason(port_dir: &Path, count: usize) -> String {
    let notes = count_files(port_dir, |p| {
        blackboard::noted_file(p).is_some() && image_or_its_note(p)
    });
    let mut reason = format!("image port expects exactly 1 image file, found {count}");
    if notes > 0 {
        reason.push_str(&format!(
            " ({notes} of them too large to ship, kept on the Runner: see its `.not-shipped.md` note)"
        ));
    }
    reason
}

pub fn validate(
    pipeline: &PipelineDef,
    node_id: &str,
    iter: i64,
    artifacts_dir: &Path,
) -> Result<(), ValidationError> {
    let node = match pipeline.nodes.iter().find(|n| n.id == node_id) {
        Some(n) => n,
        None => return Ok(()),
    };

    // The outputs are the node's production contract. Its live artifacts
    // (ADR-0089) live elsewhere and are never checked.
    let ordinary: &[Port] = &node.outputs;
    if ordinary.is_empty() {
        return Ok(());
    }

    let mut missing = Vec::new();
    let mut violations = Vec::new();

    for port in ordinary {
        if output_missing(port, node_id, iter, artifacts_dir) {
            missing.push(port.name.clone());
            continue;
        }
        if port.port_type == PortType::Image {
            let port_dir =
                crate::domain::blackboard::port_dir(artifacts_dir, node_id, iter, &port.name);
            let count = count_image_files(&port_dir);
            if count > 1 {
                violations.push(FieldViolation {
                    port: port.name.clone(),
                    field: "(image)".into(),
                    reason: image_count_reason(&port_dir, count),
                });
            }
        }
    }

    if !missing.is_empty() {
        return Err(ValidationError::MissingOutputs(missing));
    }

    if !violations.is_empty() {
        return Err(ValidationError::FrontmatterMismatch(violations));
    }

    let fm_violations = validate_frontmatter_schemas(ordinary, node_id, iter, artifacts_dir);
    if !fm_violations.is_empty() {
        return Err(ValidationError::FrontmatterMismatch(fm_violations));
    }

    Ok(())
}

fn validate_frontmatter_schemas(
    outputs: &[Port],
    node_id: &str,
    iter: i64,
    artifacts_dir: &Path,
) -> Vec<FieldViolation> {
    let mut violations = Vec::new();

    for port in outputs {
        if port.port_type != PortType::Markdown {
            continue;
        }
        let schema = match &port.frontmatter {
            Some(s) if !s.is_empty() => s,
            _ => continue,
        };

        let path =
            crate::domain::blackboard::artifact_path(artifacts_dir, node_id, iter, &port.name);
        // Kept on the Runner (its note stands here): the frontmatter the
        // routing reads is not on this disk, so the port does not validate.
        if !path.exists() {
            violations.push(FieldViolation {
                port: port.name.clone(),
                field: "(frontmatter)".into(),
                reason: "output.md is over the 8 MiB a provided Runner ships and stayed there: \
                         its frontmatter cannot be read, write it under 8 MiB"
                    .into(),
            });
            continue;
        }

        let fields =
            match pdo_pipeline::adapters::frontmatter_file::parse_frontmatter_from_file(&path) {
                Ok(f) => f,
                Err(_) => {
                    for field_name in schema.keys() {
                        violations.push(FieldViolation {
                            port: port.name.clone(),
                            field: field_name.clone(),
                            reason: "frontmatter could not be parsed".into(),
                        });
                    }
                    continue;
                }
            };

        violations.extend(frontmatter_violations(&port.name, schema, &fields));
    }

    violations
}

/// What a parsed frontmatter misses of its `schema`: the completion's rule for
/// an output, and the Run view's warning for a live artifact (ADR-0089).
pub fn frontmatter_violations(
    port_name: &str,
    schema: &HashMap<String, FrontmatterFieldDecl>,
    fields: &HashMap<String, serde_yaml::Value>,
) -> Vec<FieldViolation> {
    let mut violations = Vec::new();
    for (field_name, decl) in schema {
        validate_field(port_name, field_name, decl, fields, &mut violations);
    }
    violations
}

fn validate_field(
    port_name: &str,
    field_name: &str,
    decl: &FrontmatterFieldDecl,
    fields: &HashMap<String, serde_yaml::Value>,
    violations: &mut Vec<FieldViolation>,
) {
    let value = match fields.get(field_name) {
        Some(v) => v,
        None => {
            violations.push(FieldViolation {
                port: port_name.into(),
                field: field_name.into(),
                reason: "missing required field".into(),
            });
            return;
        }
    };

    match decl.field_type.as_str() {
        "enum" => {
            let val_str = yaml_value_to_string(value);
            if let Some(allowed) = &decl.allowed {
                if !allowed.contains(&val_str) {
                    violations.push(FieldViolation {
                        port: port_name.into(),
                        field: field_name.into(),
                        reason: format!("value '{}' not in allowed values: {:?}", val_str, allowed),
                    });
                }
            }
        }
        "int" if !value.is_i64() && !value.is_u64() => {
            violations.push(FieldViolation {
                port: port_name.into(),
                field: field_name.into(),
                reason: format!("expected int, got '{}'", yaml_value_to_string(value)),
            });
        }
        "string" if !value.is_string() => {
            violations.push(FieldViolation {
                port: port_name.into(),
                field: field_name.into(),
                reason: format!("expected string, got '{}'", yaml_value_to_string(value)),
            });
        }
        "bool" if !value.is_bool() => {
            violations.push(FieldViolation {
                port: port_name.into(),
                field: field_name.into(),
                reason: format!("expected bool, got '{}'", yaml_value_to_string(value)),
            });
        }
        "list" if !value.is_sequence() => {
            violations.push(FieldViolation {
                port: port_name.into(),
                field: field_name.into(),
                reason: format!("expected list, got '{}'", yaml_value_to_string(value)),
            });
        }
        _ => {}
    }
}

fn yaml_value_to_string(v: &serde_yaml::Value) -> String {
    match v {
        serde_yaml::Value::String(s) => s.clone(),
        serde_yaml::Value::Bool(b) => b.to_string(),
        serde_yaml::Value::Number(n) => n.to_string(),
        serde_yaml::Value::Null => "null".into(),
        other => serde_yaml::to_string(other)
            .unwrap_or_default()
            .trim()
            .to_string(),
    }
}

/// The corrective nudge sent into the node's tmux session on the first frontmatter
/// mismatch.
///
/// Says **this is the one retry** on purpose (#490): the limit is 1 retry / 2
/// attempts total, and the previous wording ("please fix and retry") let an agent
/// believe it could iterate. It also aligns with the `recoverable` vocabulary of the
/// refusal contract (ADR-0035 §3): the completion was refused, the node is still
/// running, it is still the agent's turn — which is exactly what `pdo complete`'s
/// exit code `3` says, so nudge and exit code agree instead of contradicting.
pub fn corrective_message(violations: &[FieldViolation]) -> String {
    let mut msg = String::from(
        "Your output frontmatter does not match the declared schema, so your completion was REFUSED. \
         The node is still running and nothing has failed: it is still your turn. Fix the following:\n",
    );
    for v in violations {
        msg.push_str(&format!(
            "  - port '{}', field '{}': {}\n",
            v.port, v.field, v.reason
        ));
    }
    msg.push_str(
        "This is your ONE retry (limit: 1 retry, 2 attempts total) — the next mismatch fails the node. \
         After correcting, call pdo complete again. Do NOT call pdo fail.",
    );
    msg
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdo_pipeline::domain::pipeline::{FrontmatterFieldDecl, NodeDef, NodeType, Port, PortType};
    use std::collections::HashMap;
    use tempfile::TempDir;

    fn make_pipeline(nodes: Vec<NodeDef>) -> PipelineDef {
        PipelineDef {
            name: "test".into(),
            version: None,
            variables: HashMap::new(),
            nodes,
            edges: Vec::new(),
            loops: Vec::new(),
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        }
    }

    fn make_node(id: &str, outputs: Vec<Port>) -> NodeDef {
        NodeDef {
            free_live_artifacts: false,
            live_artifacts: Vec::new(),
            skills: Vec::new(),
            isolated_worktree: None,
            id: id.into(),
            name: id.into(),
            node_type: NodeType::Agent,
            inputs: Vec::new(),
            outputs,
            interactive: false,
            view: None,
            max_iter: None,
            over: None,
            pin_harness: None,
            harnesses: Default::default(),
            agent_choice: None,
            auto_fail: None,
            orchestrator: false,
            on_demand: false,
            interface_template: None,
        }
    }

    fn port(name: &str) -> Port {
        Port {
            name: name.into(),
            port_type: PortType::Markdown,
            frontmatter: None,
            when: None,
            description: None,
            instructions: None,
            required: false,
        }
    }

    fn typed_port(name: &str, schema: HashMap<String, FrontmatterFieldDecl>) -> Port {
        Port {
            name: name.into(),
            port_type: PortType::Markdown,
            frontmatter: Some(schema),
            when: None,
            description: None,
            instructions: None,
            required: false,
        }
    }

    fn field_decl(field_type: &str, allowed: Option<Vec<&str>>) -> FrontmatterFieldDecl {
        FrontmatterFieldDecl {
            field_type: field_type.into(),
            allowed: allowed.map(|a| a.into_iter().map(String::from).collect()),
        }
    }

    fn write_artifact(dir: &Path, node_id: &str, iter: i64, port_name: &str, content: &str) {
        let d = dir
            .join(node_id)
            .join(format!("iter-{iter}"))
            .join(port_name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("output.md"), content).unwrap();
    }

    #[test]
    fn a_live_artifact_never_refuses_the_completion() {
        // ADR-0089: declared, absent, or with a frontmatter that misses its
        // schema — the completion only reads the outputs.
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_artifact(artifacts, "writer", 1, "report", "done");
        let live = artifacts.join("writer/iter-1/live");
        std::fs::create_dir_all(&live).unwrap();
        std::fs::write(live.join("draft.md"), "---\nverdict: [unclosed\n").unwrap();
        let mut node = make_node("writer", vec![port("report")]);
        for name in ["progress", "draft"] {
            node.live_artifacts
                .push(pdo_pipeline::domain::pipeline::LiveArtifact {
                    name: name.into(),
                    port_type: PortType::Markdown,
                    instructions: None,
                    frontmatter: Some(
                        [(
                            "verdict".to_string(),
                            field_decl("enum", Some(vec!["PASS"])),
                        )]
                        .into_iter()
                        .collect(),
                    ),
                });
        }
        node.free_live_artifacts = true;
        let pipeline = make_pipeline(vec![node]);
        assert_eq!(validate(&pipeline, "writer", 1, artifacts), Ok(()));
    }

    #[test]
    fn all_outputs_present() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_artifact(
            artifacts,
            "reviewer",
            1,
            "review",
            "---\nverdict: PASS\n---\nLGTM",
        );
        let pipeline = make_pipeline(vec![make_node("reviewer", vec![port("review")])]);
        assert!(validate(&pipeline, "reviewer", 1, artifacts).is_ok());
    }

    #[test]
    fn single_output_missing() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_artifact(artifacts, "reviewer", 1, "summary", "done");
        let pipeline = make_pipeline(vec![make_node(
            "reviewer",
            vec![port("review"), port("summary")],
        )]);
        let result = validate(&pipeline, "reviewer", 1, artifacts);
        assert!(matches!(result, Err(ValidationError::MissingOutputs(ref m)) if m == &["review"]));
    }

    #[test]
    fn a_legacy_repeated_output_is_checked_at_the_current_iteration_only() {
        // The completion check no longer reads an output's `repeated`: the key is
        // dropped at parse, and a file from an earlier iteration does not count.
        let yaml = r#"
name: legacy-repeated
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: impl
    name: impl
    type: agent
    outputs:
      - name: patches
        repeated: true
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges: []
"#;
        let pipeline = pdo_pipeline::domain::pipeline::parse_pipeline(yaml)
            .unwrap()
            .pipeline;
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_artifact(artifacts, "impl", 1, "patches", "patch 1");
        assert!(validate(&pipeline, "impl", 1, artifacts).is_ok());
        let result = validate(&pipeline, "impl", 2, artifacts);
        assert!(matches!(result, Err(ValidationError::MissingOutputs(ref m)) if m == &["patches"]));
    }

    #[test]
    fn mix_of_present_and_missing() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_artifact(artifacts, "worker", 2, "summary", "done");
        let pipeline = make_pipeline(vec![make_node(
            "worker",
            vec![port("summary"), port("report"), port("metrics")],
        )]);
        let result = validate(&pipeline, "worker", 2, artifacts);
        match result {
            Err(ValidationError::MissingOutputs(mut m)) => {
                m.sort();
                assert_eq!(m, vec!["metrics", "report"]);
            }
            other => panic!("expected MissingOutputs, got {other:?}"),
        }
    }

    #[test]
    fn node_with_zero_outputs_always_ok() {
        let tmp = TempDir::new().unwrap();
        let pipeline = make_pipeline(vec![make_node("noop", vec![])]);
        assert!(validate(&pipeline, "noop", 1, tmp.path()).is_ok());
    }

    #[test]
    fn unknown_node_returns_ok() {
        let tmp = TempDir::new().unwrap();
        let pipeline = make_pipeline(vec![]);
        assert!(validate(&pipeline, "ghost", 1, tmp.path()).is_ok());
    }

    #[test]
    fn enum_valid_value_passes() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_artifact(
            artifacts,
            "rev",
            1,
            "review",
            "---\nverdict: PASS\n---\nLGTM",
        );
        let schema = HashMap::from([(
            "verdict".into(),
            field_decl("enum", Some(vec!["PASS", "FAIL"])),
        )]);
        let pipeline = make_pipeline(vec![make_node("rev", vec![typed_port("review", schema)])]);
        assert!(validate(&pipeline, "rev", 1, artifacts).is_ok());
    }

    #[test]
    fn enum_invalid_value_fails() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_artifact(
            artifacts,
            "rev",
            1,
            "review",
            "---\nverdict: MAYBE\n---\nbody",
        );
        let schema = HashMap::from([(
            "verdict".into(),
            field_decl("enum", Some(vec!["PASS", "FAIL"])),
        )]);
        let pipeline = make_pipeline(vec![make_node("rev", vec![typed_port("review", schema)])]);
        let result = validate(&pipeline, "rev", 1, artifacts);
        match result {
            Err(ValidationError::FrontmatterMismatch(v)) => {
                assert_eq!(v.len(), 1);
                assert_eq!(v[0].field, "verdict");
                assert!(v[0].reason.contains("MAYBE"));
            }
            other => panic!("expected FrontmatterMismatch, got {other:?}"),
        }
    }

    #[test]
    fn int_valid_value_passes() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_artifact(artifacts, "node", 1, "out", "---\nscore: 42\n---\nbody");
        let schema = HashMap::from([("score".into(), field_decl("int", None))]);
        let pipeline = make_pipeline(vec![make_node("node", vec![typed_port("out", schema)])]);
        assert!(validate(&pipeline, "node", 1, artifacts).is_ok());
    }

    #[test]
    fn int_string_value_fails() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_artifact(artifacts, "node", 1, "out", "---\nscore: high\n---\nbody");
        let schema = HashMap::from([("score".into(), field_decl("int", None))]);
        let pipeline = make_pipeline(vec![make_node("node", vec![typed_port("out", schema)])]);
        let result = validate(&pipeline, "node", 1, artifacts);
        match result {
            Err(ValidationError::FrontmatterMismatch(v)) => {
                assert_eq!(v[0].field, "score");
                assert!(v[0].reason.contains("expected int"));
            }
            other => panic!("expected FrontmatterMismatch, got {other:?}"),
        }
    }

    #[test]
    fn string_valid_value_passes() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_artifact(
            artifacts,
            "node",
            1,
            "out",
            "---\ntitle: hello world\n---\nbody",
        );
        let schema = HashMap::from([("title".into(), field_decl("string", None))]);
        let pipeline = make_pipeline(vec![make_node("node", vec![typed_port("out", schema)])]);
        assert!(validate(&pipeline, "node", 1, artifacts).is_ok());
    }

    #[test]
    fn string_int_value_fails() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_artifact(artifacts, "node", 1, "out", "---\ntitle: 42\n---\nbody");
        let schema = HashMap::from([("title".into(), field_decl("string", None))]);
        let pipeline = make_pipeline(vec![make_node("node", vec![typed_port("out", schema)])]);
        let result = validate(&pipeline, "node", 1, artifacts);
        match result {
            Err(ValidationError::FrontmatterMismatch(v)) => {
                assert_eq!(v[0].field, "title");
                assert!(v[0].reason.contains("expected string"));
            }
            other => panic!("expected FrontmatterMismatch, got {other:?}"),
        }
    }

    #[test]
    fn bool_valid_value_passes() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_artifact(
            artifacts,
            "node",
            1,
            "out",
            "---\napproved: true\n---\nbody",
        );
        let schema = HashMap::from([("approved".into(), field_decl("bool", None))]);
        let pipeline = make_pipeline(vec![make_node("node", vec![typed_port("out", schema)])]);
        assert!(validate(&pipeline, "node", 1, artifacts).is_ok());
    }

    #[test]
    fn bool_string_value_fails() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_artifact(
            artifacts,
            "node",
            1,
            "out",
            "---\napproved: yes_please\n---\nbody",
        );
        let schema = HashMap::from([("approved".into(), field_decl("bool", None))]);
        let pipeline = make_pipeline(vec![make_node("node", vec![typed_port("out", schema)])]);
        let result = validate(&pipeline, "node", 1, artifacts);
        match result {
            Err(ValidationError::FrontmatterMismatch(v)) => {
                assert_eq!(v[0].field, "approved");
                assert!(v[0].reason.contains("expected bool"));
            }
            other => panic!("expected FrontmatterMismatch, got {other:?}"),
        }
    }

    #[test]
    fn list_valid_value_passes() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_artifact(
            artifacts,
            "node",
            1,
            "out",
            "---\nissues:\n  - foo\n  - bar\n---\nbody",
        );
        let schema = HashMap::from([("issues".into(), field_decl("list", None))]);
        let pipeline = make_pipeline(vec![make_node("node", vec![typed_port("out", schema)])]);
        assert!(validate(&pipeline, "node", 1, artifacts).is_ok());
    }

    #[test]
    fn list_scalar_value_fails() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_artifact(artifacts, "node", 1, "out", "---\nissues: none\n---\nbody");
        let schema = HashMap::from([("issues".into(), field_decl("list", None))]);
        let pipeline = make_pipeline(vec![make_node("node", vec![typed_port("out", schema)])]);
        let result = validate(&pipeline, "node", 1, artifacts);
        match result {
            Err(ValidationError::FrontmatterMismatch(v)) => {
                assert_eq!(v[0].field, "issues");
                assert!(v[0].reason.contains("expected list"));
            }
            other => panic!("expected FrontmatterMismatch, got {other:?}"),
        }
    }

    #[test]
    fn missing_required_field_fails() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_artifact(artifacts, "node", 1, "out", "---\nother: value\n---\nbody");
        let schema = HashMap::from([(
            "verdict".into(),
            field_decl("enum", Some(vec!["PASS", "FAIL"])),
        )]);
        let pipeline = make_pipeline(vec![make_node("node", vec![typed_port("out", schema)])]);
        let result = validate(&pipeline, "node", 1, artifacts);
        match result {
            Err(ValidationError::FrontmatterMismatch(v)) => {
                assert_eq!(v[0].field, "verdict");
                assert!(v[0].reason.contains("missing"));
            }
            other => panic!("expected FrontmatterMismatch, got {other:?}"),
        }
    }

    #[test]
    fn port_without_schema_skips_content_validation() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_artifact(artifacts, "node", 1, "out", "just text no frontmatter");
        let pipeline = make_pipeline(vec![make_node("node", vec![port("out")])]);
        assert!(validate(&pipeline, "node", 1, artifacts).is_ok());
    }

    #[test]
    fn corrective_message_lists_all_violations() {
        let violations = vec![
            FieldViolation {
                port: "review".into(),
                field: "verdict".into(),
                reason: "value 'MAYBE' not in allowed values: [\"PASS\", \"FAIL\"]".into(),
            },
            FieldViolation {
                port: "review".into(),
                field: "score".into(),
                reason: "expected int, got 'high'".into(),
            },
        ];
        let msg = corrective_message(&violations);
        assert!(msg.contains("verdict"));
        assert!(msg.contains("score"));
        assert!(msg.contains("pdo complete"));
    }

    fn image_port(name: &str) -> Port {
        Port {
            name: name.into(),
            port_type: PortType::Image,
            frontmatter: None,
            when: None,
            description: None,
            instructions: None,
            required: false,
        }
    }

    fn image_list_port(name: &str) -> Port {
        Port {
            name: name.into(),
            port_type: PortType::ImageList,
            frontmatter: None,
            when: None,
            description: None,
            instructions: None,
            required: false,
        }
    }

    fn write_image(dir: &Path, node_id: &str, iter: i64, port_name: &str, filename: &str) {
        let d = dir
            .join(node_id)
            .join(format!("iter-{iter}"))
            .join(port_name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(filename), b"fake image data").unwrap();
    }

    #[test]
    fn image_port_with_one_image_passes() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_image(artifacts, "node", 1, "screenshot", "output.png");
        let pipeline = make_pipeline(vec![make_node("node", vec![image_port("screenshot")])]);
        assert!(validate(&pipeline, "node", 1, artifacts).is_ok());
    }

    #[test]
    fn image_port_with_no_files_missing() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        let pipeline = make_pipeline(vec![make_node("node", vec![image_port("screenshot")])]);
        let result = validate(&pipeline, "node", 1, artifacts);
        assert!(
            matches!(result, Err(ValidationError::MissingOutputs(ref m)) if m == &["screenshot"])
        );
    }

    #[test]
    fn image_port_with_two_images_fails() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_image(artifacts, "node", 1, "screenshot", "a.png");
        write_image(artifacts, "node", 1, "screenshot", "b.jpg");
        let pipeline = make_pipeline(vec![make_node("node", vec![image_port("screenshot")])]);
        let result = validate(&pipeline, "node", 1, artifacts);
        match result {
            Err(ValidationError::FrontmatterMismatch(v)) => {
                assert_eq!(v.len(), 1);
                assert!(v[0].reason.contains("exactly 1"));
            }
            other => panic!("expected FrontmatterMismatch, got {other:?}"),
        }
    }

    #[test]
    fn image_port_ignores_non_image_files() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        let d = artifacts.join("node/iter-1/screenshot");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("notes.txt"), "not an image").unwrap();
        let pipeline = make_pipeline(vec![make_node("node", vec![image_port("screenshot")])]);
        let result = validate(&pipeline, "node", 1, artifacts);
        assert!(matches!(result, Err(ValidationError::MissingOutputs(_))));
    }

    #[test]
    fn image_port_accepts_all_extensions() {
        for ext in &["png", "jpg", "jpeg", "webp", "gif"] {
            let tmp = TempDir::new().unwrap();
            let artifacts = tmp.path();
            write_image(artifacts, "node", 1, "img", &format!("photo.{ext}"));
            let pipeline = make_pipeline(vec![make_node("node", vec![image_port("img")])]);
            assert!(
                validate(&pipeline, "node", 1, artifacts).is_ok(),
                "extension .{ext} should be accepted"
            );
        }
    }

    #[test]
    fn image_list_port_with_one_image_passes() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_image(artifacts, "node", 1, "gallery", "photo.png");
        let pipeline = make_pipeline(vec![make_node("node", vec![image_list_port("gallery")])]);
        assert!(validate(&pipeline, "node", 1, artifacts).is_ok());
    }

    #[test]
    fn image_list_port_with_multiple_images_passes() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_image(artifacts, "node", 1, "gallery", "a.png");
        write_image(artifacts, "node", 1, "gallery", "b.jpg");
        write_image(artifacts, "node", 1, "gallery", "c.webp");
        let pipeline = make_pipeline(vec![make_node("node", vec![image_list_port("gallery")])]);
        assert!(validate(&pipeline, "node", 1, artifacts).is_ok());
    }

    #[test]
    fn image_list_port_with_no_images_missing() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        let pipeline = make_pipeline(vec![make_node("node", vec![image_list_port("gallery")])]);
        let result = validate(&pipeline, "node", 1, artifacts);
        assert!(matches!(result, Err(ValidationError::MissingOutputs(ref m)) if m == &["gallery"]));
    }

    #[test]
    fn a_file_kept_on_the_runner_is_written_through_its_note() {
        let tmp = TempDir::new().unwrap();
        let gif = tmp.path().join("walkthrough.gif");
        assert!(!written(&gif));
        std::fs::write(blackboard::note_path_of(&gif), "stayed").unwrap();
        assert!(written(&gif));
    }

    #[test]
    fn the_note_of_an_image_stands_for_an_image_until_the_image_is_back() {
        let tmp = TempDir::new().unwrap();
        let gif = tmp.path().join("walkthrough.gif");
        let note = blackboard::note_path_of(&gif);
        std::fs::write(&note, "stayed").unwrap();
        assert!(image_or_its_note(&note));
        assert!(!image_or_its_note(&blackboard::note_path_of(
            &tmp.path().join("output.md")
        )));
        std::fs::write(&gif, b"gif").unwrap();
        assert!(!image_or_its_note(&note), "a note beside its file is stale");
        assert!(image_or_its_note(&gif));
    }

    /// CORE-504: what a provided Runner ships in place of an output over the
    /// link's 8 MiB file limit.
    fn write_note(dir: &Path, node_id: &str, iter: i64, port_name: &str, file: &str) {
        let d = dir
            .join(node_id)
            .join(format!("iter-{iter}"))
            .join(port_name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join(format!("{file}.not-shipped.md")),
            "stayed on the Runner",
        )
        .unwrap();
    }

    #[test]
    fn an_image_kept_on_the_runner_fills_its_port_through_its_note() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_note(artifacts, "g", 1, "walk", "walkthrough.gif");
        write_image(artifacts, "g", 1, "shots", "01-small.png");
        write_note(artifacts, "g", 1, "shots", "02-huge.png");
        let pipeline = make_pipeline(vec![make_node(
            "g",
            vec![image_port("walk"), image_list_port("shots")],
        )]);
        assert_eq!(validate(&pipeline, "g", 1, artifacts), Ok(()));
    }

    #[test]
    fn the_note_of_a_second_image_still_makes_two_images() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_image(artifacts, "g", 1, "walk", "a.png");
        write_note(artifacts, "g", 1, "walk", "b.gif");
        let pipeline = make_pipeline(vec![make_node("g", vec![image_port("walk")])]);
        match validate(&pipeline, "g", 1, artifacts) {
            Err(ValidationError::FrontmatterMismatch(v)) => {
                assert!(v[0].reason.contains("found 2"), "{}", v[0].reason);
                assert!(
                    v[0].reason.contains("1 of them too large to ship"),
                    "{}",
                    v[0].reason
                );
            }
            other => panic!("expected FrontmatterMismatch, got {other:?}"),
        }
    }

    #[test]
    fn a_markdown_output_kept_on_the_runner_is_present_without_a_schema() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_note(artifacts, "reviewer", 1, "review", "output.md");
        let pipeline = make_pipeline(vec![make_node("reviewer", vec![port("review")])]);
        assert_eq!(validate(&pipeline, "reviewer", 1, artifacts), Ok(()));
    }

    /// Its frontmatter, which the routing reads, is not on the daemon's disk:
    /// the port is refused naming the limit, never routed on nothing.
    #[test]
    fn a_markdown_output_kept_on_the_runner_with_a_schema_is_refused_naming_the_limit() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_note(artifacts, "reviewer", 1, "review", "output.md");
        let schema: HashMap<String, FrontmatterFieldDecl> = [(
            "verdict".to_string(),
            field_decl("enum", Some(vec!["PASS"])),
        )]
        .into_iter()
        .collect();
        let pipeline = make_pipeline(vec![make_node(
            "reviewer",
            vec![typed_port("review", schema)],
        )]);
        match validate(&pipeline, "reviewer", 1, artifacts) {
            Err(ValidationError::FrontmatterMismatch(v)) => {
                assert_eq!(v.len(), 1);
                assert!(v[0].reason.contains("8 MiB"), "{}", v[0].reason);
            }
            other => panic!("expected FrontmatterMismatch, got {other:?}"),
        }
    }

    #[test]
    fn the_note_of_a_non_image_leaves_an_image_port_missing() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_note(artifacts, "g", 1, "walk", "capture.bin");
        let pipeline = make_pipeline(vec![make_node("g", vec![image_port("walk")])]);
        assert!(matches!(
            validate(&pipeline, "g", 1, artifacts),
            Err(ValidationError::MissingOutputs(_))
        ));
    }

    fn files_port(name: &str) -> Port {
        Port {
            port_type: PortType::Files,
            ..image_list_port(name)
        }
    }

    #[test]
    fn files_port_with_files_of_any_format_passes() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        let d = artifacts.join("node/iter-1/exports");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("report.pdf"), b"%PDF").unwrap();
        std::fs::write(d.join("rows.csv"), "a,b\n").unwrap();
        let pipeline = make_pipeline(vec![make_node("node", vec![files_port("exports")])]);
        assert!(validate(&pipeline, "node", 1, artifacts).is_ok());
    }

    #[test]
    fn files_port_with_one_file_passes() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        let d = artifacts.join("node/iter-1/exports");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("README"), "x").unwrap();
        let pipeline = make_pipeline(vec![make_node("node", vec![files_port("exports")])]);
        assert!(validate(&pipeline, "node", 1, artifacts).is_ok());
    }

    #[test]
    fn files_port_with_an_empty_folder_is_missing() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        // A sub-folder is no file of the port.
        std::fs::create_dir_all(artifacts.join("node/iter-1/exports/nested")).unwrap();
        let pipeline = make_pipeline(vec![make_node("node", vec![files_port("exports")])]);
        let result = validate(&pipeline, "node", 1, artifacts);
        assert!(matches!(result, Err(ValidationError::MissingOutputs(ref m)) if m == &["exports"]));
    }

    fn html_port(name: &str) -> Port {
        Port {
            name: name.into(),
            port_type: PortType::Html,
            frontmatter: None,
            when: None,
            description: None,
            instructions: None,
            required: false,
        }
    }

    fn write_html(dir: &Path, node_id: &str, iter: i64, port_name: &str, content: &str) {
        let d = dir
            .join(node_id)
            .join(format!("iter-{iter}"))
            .join(port_name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("output.html"), content).unwrap();
    }

    #[test]
    fn html_port_with_output_html_passes() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_html(artifacts, "designer", 1, "report", "<h1>ok</h1>");
        let pipeline = make_pipeline(vec![make_node("designer", vec![html_port("report")])]);
        assert!(validate(&pipeline, "designer", 1, artifacts).is_ok());
    }

    #[test]
    fn html_port_without_output_html_is_missing() {
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        let pipeline = make_pipeline(vec![make_node("designer", vec![html_port("report")])]);
        let result = validate(&pipeline, "designer", 1, artifacts);
        assert!(matches!(result, Err(ValidationError::MissingOutputs(ref m)) if m == &["report"]));
    }

    #[test]
    fn html_port_ignores_a_stray_output_md() {
        // A parasitic `output.md` in the html port dir must not be mistaken for
        // the html artifact — only `output.html` counts.
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_artifact(artifacts, "designer", 1, "report", "# not the artifact");
        let pipeline = make_pipeline(vec![make_node("designer", vec![html_port("report")])]);
        let result = validate(&pipeline, "designer", 1, artifacts);
        assert!(matches!(result, Err(ValidationError::MissingOutputs(ref m)) if m == &["report"]));
    }

    #[test]
    fn html_port_does_not_validate_frontmatter() {
        // An html artifact carries no frontmatter; the frontmatter-schema pass
        // skips non-markdown ports, so even content that looks like a broken
        // frontmatter fence passes as long as the file exists.
        let tmp = TempDir::new().unwrap();
        let artifacts = tmp.path();
        write_html(artifacts, "designer", 1, "report", "---\nnot: really\n");
        let pipeline = make_pipeline(vec![make_node("designer", vec![html_port("report")])]);
        assert!(validate(&pipeline, "designer", 1, artifacts).is_ok());
    }
}
