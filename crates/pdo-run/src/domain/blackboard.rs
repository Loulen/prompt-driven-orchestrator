use std::path::{Path, PathBuf};

/// The item of one lap of a collection, which its fan-out deposits once under
/// `<artifacts>/<entry>/iter-<n>/` (ADR-0011).
pub const ITEM_FILE: &str = "_item.md";

pub fn port_dir(artifacts_dir: &Path, node_id: &str, iter: i64, port_name: &str) -> PathBuf {
    artifacts_dir
        .join(node_id)
        .join(format!("iter-{iter}"))
        .join(port_name)
}

pub fn artifact_path(artifacts_dir: &Path, node_id: &str, iter: i64, port_name: &str) -> PathBuf {
    port_dir(artifacts_dir, node_id, iter, port_name).join("output.md")
}

/// Path of an `html` output port's file. A dedicated helper localizes the
/// `output.html` choice to the output sites that emit it, keeping the
/// type-blind input side (which always reads `output.md`) untouched.
pub fn artifact_path_html(
    artifacts_dir: &Path,
    node_id: &str,
    iter: i64,
    port_name: &str,
) -> PathBuf {
    port_dir(artifacts_dir, node_id, iter, port_name).join("output.html")
}

#[allow(dead_code)]
pub fn artifact_exists(artifacts_dir: &Path, node_id: &str, iter: i64, port_name: &str) -> bool {
    artifact_path(artifacts_dir, node_id, iter, port_name).exists()
}

/// `<artifacts>/<node>/iter-<n>/live/`: where the node publishes its live
/// artifacts while it works (ADR-0089).
pub fn live_dir(artifacts_dir: &Path, node_id: &str, iter: i64) -> PathBuf {
    artifacts_dir
        .join(node_id)
        .join(format!("iter-{iter}"))
        .join(pdo_pipeline::domain::pipeline::LIVE_DIR)
}

/// The note that stands for `file` once it stayed on a provided Runner, too
/// large to cross its link (CORE-504, ADR-0114 §29): `x.gif` ->
/// `x.gif.not-shipped.md`, next to it.
pub fn note_path_of(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_os_string();
    name.push(pdo_runner::domain::seed_batches::NOT_SHIPPED_SUFFIX);
    PathBuf::from(name)
}

/// The file `path` is the note of, when it is one.
pub fn noted_file(path: &Path) -> Option<PathBuf> {
    path.to_string_lossy()
        .strip_suffix(pdo_runner::domain::seed_batches::NOT_SHIPPED_SUFFIX)
        .map(PathBuf::from)
}

pub fn input_path(artifacts_dir: &Path) -> PathBuf {
    artifacts_dir.join("_input").join("output.md")
}

/// The Blackboard folder of the files a user imported into a running node, a
/// sibling of `_input/`: inside the artifacts, so never committed and removed
/// with the Run.
const ATTACHMENTS_DIR: &str = "_attachments";

/// `<artifacts>/_attachments/<node-id>/`: one folder per node, so who received
/// what stays readable.
pub fn node_attachments_dir(artifacts_dir: &Path, node_id: &str) -> PathBuf {
    artifacts_dir.join(ATTACHMENTS_DIR).join(node_id)
}

/// The `n`-th variant of a name already taken: `contrat.pdf` -> `contrat-1.pdf`,
/// `README` -> `README-1`, `.env` -> `.env-1`.
pub fn suffixed_name(name: &str, n: u32) -> String {
    match name.rfind('.') {
        Some(dot) if dot > 0 => format!("{}-{n}{}", &name[..dot], &name[dot..]),
        _ => format!("{name}-{n}"),
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    /// Where a file given to a running node goes, and the name it takes when there is one already.
    #[test]
    fn the_files_given_to_a_node() {
        let given = node_attachments_dir(Path::new("/artifacts"), "grill");
        assert_eq!(given, Path::new("/artifacts/_attachments/grill"));
        let names = [
            ("contrat.pdf", "contrat-2.pdf"),
            ("archive.tar.gz", "archive.tar-2.gz"),
            ("README", "README-2"),
            (".env", ".env-2"),
        ];
        assert_eq!(
            names.map(|(name, _)| suffixed_name(name, 2)),
            names.map(|(_, other)| other)
        );
    }
}
