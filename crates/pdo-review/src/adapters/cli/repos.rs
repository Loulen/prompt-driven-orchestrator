//! `pdo review repos` (CORE-384): the repositories a Run's Review covers.

use anyhow::Result;
use pdo_platform::adapters::cli::daemon::{print_json, segment, Daemon};
use serde_json::Value;

/// `GET /runs/<id>/review/repos`, as JSON or one line per repository.
pub(super) fn print(daemon: &Daemon, run_id: &str, json: bool) -> Result<()> {
    let repos = daemon
        .get(&format!("/runs/{}/review/repos", segment(run_id)))?
        .ok()?
        .json()?;
    if json {
        print_json(&repos);
    } else {
        print!("{}", repos_lines(&repos));
    }
    Ok(())
}
/// One line per reviewed repository (`--repo`, role, files, comments), then
/// the read-only ones, left out.
fn repos_lines(repos: &Value) -> String {
    let mut out = String::new();
    for r in repos["repos"].as_array().into_iter().flatten() {
        let files = r["files"]
            .as_u64()
            .map_or_else(|| "?".to_string(), |n| n.to_string());
        out.push_str(&format!(
            "{}\t{}\t{} files\t{} comments\t{}\n",
            r["id"].as_str().unwrap_or("(primary)"),
            r["role"].as_str().unwrap_or_default(),
            files,
            r["comments"].as_u64().unwrap_or(0),
            r["path"].as_str().unwrap_or_default(),
        ));
    }
    let read_only: Vec<&str> = repos["read_only"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    if !read_only.is_empty() {
        out.push_str(&format!(
            "read-only, not reviewed: {}\n",
            read_only.join(", ")
        ));
    }
    out
}
