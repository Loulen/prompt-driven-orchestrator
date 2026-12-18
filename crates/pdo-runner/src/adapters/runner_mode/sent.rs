//! The files an agent's command names, joined to its call on the way to the
//! daemon, which does not share this Runner's disk: the folder of `pdo page
//! mount` (`POST /pages`; none for a mount de port) and the files the
//! arguments of `pdo ext <id>` (`POST /ext-cli/<id>`) name, read here. The daemon writes them on its side
//! and works on its copy (`pdo_kernel::sent_files`).
//!
//! At most [`MAX_SENT_BYTES`] per command: past it, the call never leaves and
//! the agent reads why.

use std::path::{Path, PathBuf};

use pdo_kernel::sent_files::{normalized, too_large, SentFile, MAX_SENT_BYTES};
use serde_json::Value;

/// What becomes of a call's body.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Joined {
    /// Nothing to join: the body goes as it is.
    Unchanged,
    /// The body, with the files it names.
    Body(Vec<u8>),
    /// The files are too large to send: the sentence the agent reads.
    TooLarge(String),
}

/// Join to the call `method path` the files its body names on this disk.
pub(super) fn join_files(method: &str, path: &str, body: &[u8]) -> Joined {
    if method != "POST" {
        return Joined::Unchanged;
    }
    let route = path.split('?').next().unwrap_or(path);
    let Ok(Value::Object(mut fields)) = serde_json::from_slice::<Value>(body) else {
        return Joined::Unchanged;
    };
    if fields.contains_key("files") {
        return Joined::Unchanged;
    }
    let files = if route == "/pages" {
        let Some(directory) = fields.get("directory").and_then(Value::as_str) else {
            return Joined::Unchanged;
        };
        match folder(Path::new(directory)) {
            Ok(Some(files)) => files,
            Ok(None) => return Joined::Unchanged,
            Err(refusal) => return Joined::TooLarge(refusal),
        }
    } else if route.starts_with("/ext-cli/") {
        let cwd = fields.get("cwd").and_then(Value::as_str).map(PathBuf::from);
        let args: Vec<String> = fields
            .get("args")
            .and_then(Value::as_array)
            .map(|args| {
                args.iter()
                    .filter_map(|a| a.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        match named_files(cwd.as_deref(), &args) {
            Ok(files) if files.is_empty() => return Joined::Unchanged,
            Ok(files) => files,
            Err(refusal) => return Joined::TooLarge(refusal),
        }
    } else {
        return Joined::Unchanged;
    };
    fields.insert(
        "files".to_string(),
        serde_json::to_value(files).unwrap_or(Value::Null),
    );
    match serde_json::to_vec(&Value::Object(fields)) {
        Ok(body) => Joined::Body(body),
        Err(_) => Joined::Unchanged,
    }
}

/// Every regular file under `dir`, relative to it; `None` when `dir` is no
/// folder here (the daemon says so); `Err` past [`MAX_SENT_BYTES`].
fn folder(dir: &Path) -> Result<Option<Vec<SentFile>>, String> {
    if !dir.is_dir() {
        return Ok(None);
    }
    let mut listed = Vec::new();
    list(dir, Path::new(""), &mut listed);
    let total: u64 = listed.iter().map(|(_, len)| len).sum();
    if total > MAX_SENT_BYTES {
        return Err(too_large(&format!("`{}`", dir.display()), total));
    }
    let mut files = Vec::new();
    for (rel, _) in listed {
        if let Ok(content) = std::fs::read(dir.join(&rel)) {
            files.push(SentFile {
                path: rel.to_string_lossy().into_owned(),
                content,
            });
        }
    }
    Ok(Some(files))
}

/// The regular files under `dir` (relative to it) and their sizes; links
/// left aside, as the daemon never follows one in a page.
fn list(dir: &Path, rel: &Path, out: &mut Vec<(PathBuf, u64)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(meta) = std::fs::symlink_metadata(entry.path()) else {
            continue;
        };
        let rel = rel.join(entry.file_name());
        if meta.is_dir() {
            list(&entry.path(), &rel, out);
        } else if meta.is_file() {
            out.push((rel, meta.len()));
        }
    }
}

/// The files the arguments name on this disk (relative to `cwd` or
/// absolute), each under its absolute path; `Err` past [`MAX_SENT_BYTES`].
fn named_files(cwd: Option<&Path>, args: &[String]) -> Result<Vec<SentFile>, String> {
    let mut files: Vec<SentFile> = Vec::new();
    let mut total = 0u64;
    for arg in args {
        if arg.is_empty() || arg.starts_with('-') {
            continue;
        }
        let path = Path::new(arg);
        let path = match (path.is_absolute(), cwd) {
            (true, _) => normalized(path),
            (false, Some(cwd)) => normalized(&cwd.join(path)),
            (false, None) => continue,
        };
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        let key = path.to_string_lossy().into_owned();
        if !meta.is_file() || files.iter().any(|f| f.path == key) {
            continue;
        }
        if meta.len() > MAX_SENT_BYTES {
            return Err(too_large(&format!("`{arg}`"), meta.len()));
        }
        if total + meta.len() > MAX_SENT_BYTES {
            return Err(too_large("the files of this command", total + meta.len()));
        }
        if let Ok(content) = std::fs::read(&path) {
            total += content.len() as u64;
            files.push(SentFile { path: key, content });
        }
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sent(joined: Joined) -> Value {
        match joined {
            Joined::Body(body) => serde_json::from_slice(&body).unwrap(),
            other => panic!("nothing joined: {other:?}"),
        }
    }

    #[test]
    fn a_page_mount_carries_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("index.html"), "<h1>hi</h1>").unwrap();
        std::fs::create_dir(dir.path().join("img")).unwrap();
        std::fs::write(dir.path().join("img/a.png"), [0u8, 1]).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc/hostname", dir.path().join("out")).unwrap();
        let body = json!({"name": "proto", "directory": dir.path()});
        let body = sent(join_files(
            "POST",
            "/pages",
            &serde_json::to_vec(&body).unwrap(),
        ));
        let files: Vec<SentFile> = serde_json::from_value(body["files"].clone()).unwrap();
        let mut paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        paths.sort();
        assert_eq!(paths, vec!["img/a.png", "index.html"]);
        assert_eq!(body["name"], "proto", "the rest of the body is kept");
    }

    #[test]
    fn a_port_mount_joins_no_file() {
        let body =
            serde_json::to_vec(&json!({"name": "app", "directory": null, "port": 5150})).unwrap();
        assert_eq!(join_files("POST", "/pages", &body), Joined::Unchanged);
    }

    #[test]
    fn a_folder_missing_here_goes_unchanged_for_the_daemon_to_refuse() {
        let body = serde_json::to_vec(&json!({"name": "p", "directory": "/nope"})).unwrap();
        assert_eq!(join_files("POST", "/pages", &body), Joined::Unchanged);
    }

    #[test]
    fn an_extension_command_carries_the_files_its_arguments_name() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("node")).unwrap();
        std::fs::write(dir.path().join("shot.png"), [7u8]).unwrap();
        let body = json!({
            "args": ["page", "attach", "My page", "../shot.png", "--force"],
            "stdin": "",
            "cwd": dir.path().join("node"),
        });
        let body = sent(join_files(
            "POST",
            "/ext-cli/x",
            &serde_json::to_vec(&body).unwrap(),
        ));
        let files: Vec<SentFile> = serde_json::from_value(body["files"].clone()).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(
            PathBuf::from(&files[0].path),
            normalized(&dir.path().join("shot.png"))
        );
        assert_eq!(files[0].content, vec![7u8]);
        assert_eq!(body["args"][3], "../shot.png", "the arguments are kept");
    }

    #[test]
    fn a_command_naming_no_file_goes_unchanged() {
        let body = serde_json::to_vec(&json!({"args": ["list"], "cwd": "/"})).unwrap();
        assert_eq!(join_files("POST", "/ext-cli/x", &body), Joined::Unchanged);
        assert_eq!(join_files("GET", "/pages", b"{}"), Joined::Unchanged);
        assert_eq!(
            join_files("POST", "/runs/r/nodes/n/done", b"{}"),
            Joined::Unchanged
        );
    }

    #[test]
    fn a_file_too_large_is_refused_naming_it() {
        let dir = tempfile::tempdir().unwrap();
        let big = std::fs::File::create(dir.path().join("big.bin")).unwrap();
        big.set_len(MAX_SENT_BYTES + 1).unwrap();
        let body = json!({"args": ["attach", "p", "big.bin"], "cwd": dir.path()});
        match join_files("POST", "/ext-cli/x", &serde_json::to_vec(&body).unwrap()) {
            Joined::TooLarge(message) => {
                assert!(message.starts_with("`big.bin` holds 50.0 MB"), "{message}")
            }
            other => panic!("{other:?}"),
        }
        let page = json!({"name": "p", "directory": dir.path()});
        match join_files("POST", "/pages", &serde_json::to_vec(&page).unwrap()) {
            Joined::TooLarge(message) => assert!(message.contains("more than the 50 MB")),
            other => panic!("{other:?}"),
        }
    }
}
