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
