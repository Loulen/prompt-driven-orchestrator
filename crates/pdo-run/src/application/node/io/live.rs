//! A node's live artifacts as the node panel reads them (ADR-0089): the
//! declared ones, produced or not, then whatever else the node published in the
//! `live/` folder of its iteration.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Serialize;
use ts_rs::TS;

use pdo_pipeline::domain::pipeline::{self, LiveArtifact, NodeDef, PortType};

use super::*;

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct LiveArtifactIO {
    pub name: String,
    pub port_type: PortType,
    /// Declared on the node; `false` for one it published freely.
    pub declared: bool,
    /// The file or the folder (ending in `/`), relative to the artifacts dir:
    /// where the artifact is, or would be.
    pub path: String,
    /// Its files on disk; empty when it is not produced.
    pub files: Vec<FileInfo>,
    /// What its frontmatter misses of the declared schema, one per field. A
    /// warning, never a refusal.
    pub schema_warnings: Vec<SchemaWarning>,
    /// When it was last written (RFC 3339), `None` when it is not produced.
    pub updated_at: Option<String>,
}

/// A field of a live artifact's frontmatter that misses its declared schema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SchemaWarning {
    /// The field, or `(frontmatter)` when the frontmatter cannot be parsed.
    pub field: String,
    pub reason: String,
}

/// The live artifacts of `node` at `iter`.
pub(super) fn resolve_live(
    node: &NodeDef,
    artifacts_dir: &Path,
    iter: i64,
    not_before: Option<chrono::DateTime<chrono::Utc>>,
    tracked: &HashSet<PathBuf>,
) -> Vec<LiveArtifactIO> {
    let live_dir = crate::domain::blackboard::live_dir(artifacts_dir, &node.id, iter);
    let mut claimed: HashSet<String> = HashSet::new();
    let mut live = Vec::new();

    for declared in &node.live_artifacts {
        let rel = declared.relative_path();
        claimed.insert(rel.trim_end_matches('/').to_string());
        let path = live_dir.join(rel.trim_end_matches('/'));
        live.push(artifact_io(
            artifacts_dir,
            &path,
            declared.name.clone(),
            declared.port_type,
            true,
            Some(declared),
            not_before,
            tracked,
        ));
    }

    let Ok(entries) = std::fs::read_dir(&live_dir) else {
        return live;
    };
    let mut free: Vec<(String, PathBuf, bool)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let file_name = entry.file_name().to_string_lossy().to_string();
            let is_dir = entry.file_type().ok()?.is_dir();
            (!claimed.contains(&file_name) && !is_scratch(&file_name))
                .then(|| (file_name, entry.path(), is_dir))
        })
        .collect();
    free.sort_by(|a, b| a.0.cmp(&b.0));
    for (file_name, path, is_dir) in free {
        let (name, port_type) = if is_dir {
            let port_type = free_folder_kind(&path);
            (file_name, port_type)
        } else {
            free_file_kind(&file_name)
        };
        live.push(artifact_io(
            artifacts_dir,
            &path,
            name,
            port_type,
            false,
            None,
            not_before,
            tracked,
        ));
    }
    live
}

/// A file an agent writes before renaming it onto its target (the preamble
/// asks for it), or a hidden one: never an artifact of its own.
fn is_scratch(file_name: &str) -> bool {
    file_name.starts_with('.') || file_name.ends_with(".tmp") || file_name.ends_with('~')
}

/// What a freely published folder is: a list of images when it holds nothing
/// else, files otherwise.
fn free_folder_kind(dir: &Path) -> PortType {
    let only_images = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .all(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            is_scratch(&name)
                || e.file_type().is_ok_and(|ft| !ft.is_file())
                || pipeline::is_image_file(Path::new(&name))
        });
    if only_images {
        PortType::ImageList
    } else {
        PortType::Files
    }
}

/// What a freely published file is, from its extension: named after its stem.
fn free_file_kind(file_name: &str) -> (String, PortType) {
    let path = Path::new(file_name);
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| file_name.to_string());
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let port_type = match ext.as_str() {
        "html" | "htm" => PortType::Html,
        _ if pipeline::is_image_file(path) => PortType::Image,
        _ => PortType::Markdown,
    };
    (stem, port_type)
}

#[allow(clippy::too_many_arguments)]
fn artifact_io(
    artifacts_dir: &Path,
    path: &Path,
    name: String,
    port_type: PortType,
    declared: bool,
    declaration: Option<&LiveArtifact>,
    not_before: Option<chrono::DateTime<chrono::Utc>>,
    tracked: &HashSet<PathBuf>,
) -> LiveArtifactIO {
    let is_folder = matches!(
        port_type,
        PortType::Image | PortType::ImageList | PortType::Files
    ) && !path.is_file();
    let mut files = if is_folder && declared && port_type != PortType::Files {
        list_image_files(artifacts_dir, path)
    } else if is_folder {
        // A folder of files, or one nobody declared: whatever it holds is the
        // artifact.
        list_folder_files(artifacts_dir, path)
    } else if path.is_file() {
        vec![if port_type == PortType::Markdown {
            file_info_with_frontmatter(artifacts_dir, path)
        } else {
            file_info(artifacts_dir, path)
        }]
    } else {
        Vec::new()
    };
    mark_inherited(artifacts_dir, &mut files, not_before, tracked);

    let schema_warnings = match (declaration.and_then(|d| d.frontmatter.as_ref()), &files[..]) {
        (Some(schema), [file]) if !schema.is_empty() && port_type == PortType::Markdown => {
            schema_warnings(&name, schema, &artifacts_dir.join(&file.path))
        }
        _ => Vec::new(),
    };

    let updated_at = files
        .iter()
        .filter_map(|f| {
            std::fs::metadata(artifacts_dir.join(&f.path))
                .and_then(|m| m.modified())
                .ok()
        })
        .max()
        .map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339());

    let mut rel = relative_path(artifacts_dir, path);
    if is_folder {
        rel.push('/');
    }
    LiveArtifactIO {
        name,
        port_type,
        declared,
        path: rel,
        files,
        schema_warnings,
        updated_at,
    }
}

/// Every file of a freely published folder, sorted, scratch files aside.
fn list_folder_files(artifacts_dir: &Path, dir: &Path) -> Vec<FileInfo> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<FileInfo> = entries
        .filter_map(Result::ok)
        .filter(|e| e.file_type().ok().is_some_and(|ft| ft.is_file()))
        .filter(|e| !is_scratch(&e.file_name().to_string_lossy()))
        .map(|e| file_info(artifacts_dir, &e.path()))
        .collect();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files
}

/// The completion's frontmatter rule, read as warnings (ADR-0089).
fn schema_warnings(
    name: &str,
    schema: &HashMap<String, pipeline::FrontmatterFieldDecl>,
    path: &Path,
) -> Vec<SchemaWarning> {
    let fields = match pdo_pipeline::adapters::frontmatter_file::parse_frontmatter_from_file(path) {
        Ok(fields) => fields,
        Err(_) => {
            return vec![SchemaWarning {
                field: "(frontmatter)".into(),
                reason: "frontmatter could not be parsed".into(),
            }]
        }
    };
    let mut warnings: Vec<SchemaWarning> =
        crate::application::node::outputs::frontmatter_violations(name, schema, &fields)
            .into_iter()
            .map(|v| SchemaWarning {
                field: v.field,
                reason: v.reason,
            })
            .collect();
    warnings.sort_by(|a, b| a.field.cmp(&b.field));
    warnings
}
