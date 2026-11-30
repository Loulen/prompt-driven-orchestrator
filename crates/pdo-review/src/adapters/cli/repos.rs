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
/// the read-only ones, left out. A Run of one repository has no count of
/// files (the Review shows no selector): its column reads `-`.
fn repos_lines(repos: &Value) -> String {
    let mut out = String::new();
    for r in repos["repos"].as_array().into_iter().flatten() {
        let files = r["files"]
            .as_u64()
            .map_or_else(|| "-".to_string(), |n| format!("{n} files"));
        out.push_str(&format!(
            "{}\t{}\t{}\t{} comments\t{}\n",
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

#[cfg(test)]
mod tests {
    use super::repos_lines;
    use serde_json::json;

    #[test]
    fn a_run_of_one_repository_prints_no_count_of_files() {
        let repos = json!({
            "repos": [{"id": null, "role": "primary", "files": null, "comments": 0, "path": "/w"}],
            "read_only": [],
        });
        assert_eq!(
            repos_lines(&repos),
            "(primary)\tprimary\t-\t0 comments\t/w\n"
        );
    }

    #[test]
    fn several_repositories_print_their_files_then_the_read_only_ones() {
        let repos = json!({
            "repos": [
                {"id": null, "role": "primary", "files": 2, "comments": 1, "path": "/w"},
                {"id": "sec", "role": "secondary", "files": 3, "comments": 0, "path": "/s"},
            ],
            "read_only": ["ro"],
        });
        assert_eq!(
            repos_lines(&repos),
            "(primary)\tprimary\t2 files\t1 comments\t/w\n\
             sec\tsecondary\t3 files\t0 comments\t/s\n\
             read-only, not reviewed: ro\n"
        );
    }
}
