//! Files and git across the link (CORE-388): what one end ships the other
//! ([`FileBlob`]s: inputs, outputs, delivered skills, transcripts) and the git
//! moves of a cloned workspace (push, fetch, fast-forward). Shared by the
//! daemon's end ([`super::remote`]) and the `pdo runner` mode
//! ([`super::runner_mode`]).

use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context};
use tracing::warn;

use crate::domain::contract::FileBlob;

use crate::domain::seed_batches::MAX_SHIPPED_BYTES;

/// Every file under `dir` (recursively), as blobs whose path is relative to
/// `root`. A symbolic link travels as one, `overwrite` says whether the
/// receiver replaces a file it already has (`overwrite_when` decides per
/// path relative to `dir`).
pub fn collect(root: &Path, dir: &Path, overwrite_when: &dyn Fn(&Path) -> bool) -> Vec<FileBlob> {
    let mut blobs = Vec::new();
    collect_into(root, dir, dir, overwrite_when, &mut blobs);
    blobs
}

fn collect_into(
    root: &Path,
    base: &Path,
    dir: &Path,
    overwrite_when: &dyn Fn(&Path) -> bool,
    out: &mut Vec<FileBlob>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        let Ok(rel) = path.strip_prefix(root) else {
            continue;
        };
        let rel_to_base = path.strip_prefix(base).unwrap_or(rel);
        if meta.file_type().is_symlink() {
            if let Ok(target) = std::fs::read_link(&path) {
                out.push(FileBlob {
                    path: rel.to_string_lossy().to_string(),
                    bytes: Vec::new(),
                    gzip: false,
                    link: Some(target.to_string_lossy().to_string()),
                    overwrite: overwrite_when(rel_to_base),
                    dir: false,
                });
            }
        } else if meta.is_dir() {
            out.push(FileBlob {
                path: rel.to_string_lossy().to_string(),
                bytes: Vec::new(),
                gzip: false,
                link: None,
                overwrite: false,
                dir: true,
            });
            collect_into(root, base, &path, overwrite_when, out);
        } else if meta.is_file() {
            if too_large_to_ship(&path, meta.len()) {
                continue;
            }
            match std::fs::read(&path) {
                Ok(bytes) => out.push(FileBlob {
                    path: rel.to_string_lossy().to_string(),
                    bytes,
                    gzip: false,
                    link: None,
                    overwrite: overwrite_when(rel_to_base),
                    dir: false,
                }),
                Err(e) => warn!("cannot read {} to ship it: {e}", path.display()),
            }
        }
    }
}

/// Whether a file of `len` bytes stays on this end (logged, ADR-0114 §29).
fn too_large_to_ship(path: &Path, len: u64) -> bool {
    let too_large = len > MAX_SHIPPED_BYTES;
    if too_large {
        warn!(
            "{} ({len} bytes) is too large to ship to the other end of the runner link \
             (limit {MAX_SHIPPED_BYTES} bytes): not shipped",
            path.display()
        );
    }
    too_large
}

/// One file (or a directory, recursively, links followed) as blobs relative
/// to `root`: what provisioning copied into a worktree.
pub fn collect_dereferenced(root: &Path, path: &Path) -> Vec<FileBlob> {
    let Ok(meta) = std::fs::metadata(path) else {
        return Vec::new();
    };
    if meta.is_dir() {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(path).into_iter().flatten().flatten() {
            out.extend(collect_dereferenced(root, &entry.path()));
        }
        return out;
    }
    let Ok(rel) = path.strip_prefix(root) else {
        return Vec::new();
    };
    if too_large_to_ship(path, meta.len()) {
        return Vec::new();
    }
    match std::fs::read(path) {
        // Checked again: the file may have grown since its metadata.
        Ok(bytes) if (bytes.len() as u64) <= MAX_SHIPPED_BYTES => vec![FileBlob {
            path: rel.to_string_lossy().to_string(),
            bytes,
            gzip: false,
            link: None,
            overwrite: false,
            dir: false,
        }],
        _ => Vec::new(),
    }
}

/// A file as one compressed blob named `name`.
pub fn gzip_blob(path: &Path, name: &str) -> Option<FileBlob> {
    let bytes = std::fs::read(path).ok()?;
    Some(FileBlob {
        path: name.to_string(),
        bytes: gzip(&bytes),
        gzip: true,
        link: None,
        overwrite: true,
        dir: false,
    })
}

/// Write `blobs` under `root`: a missing file always, an existing one only
/// when the blob says so. A path escaping `root` is refused.
pub fn write_all(root: &Path, blobs: &[FileBlob]) -> anyhow::Result<usize> {
    let mut written = 0;
    for blob in blobs {
        let rel = safe_relative(&blob.path)?;
        let dest = root.join(rel);
        if blob.dir {
            std::fs::create_dir_all(&dest).with_context(|| format!("create {}", dest.display()))?;
            continue;
        }
        let exists = std::fs::symlink_metadata(&dest).is_ok();
        if exists && !blob.overwrite {
            continue;
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("create {}", parent.display()))?;
        }
        if let Some(target) = &blob.link {
            if exists {
                let _ = std::fs::remove_file(&dest);
            }
            #[cfg(unix)]
            std::os::unix::fs::symlink(target, &dest)
                .with_context(|| format!("link {}", dest.display()))?;
        } else {
            let bytes = if blob.gzip {
                let mut out = Vec::new();
                flate2::read::GzDecoder::new(blob.bytes.as_slice())
                    .read_to_end(&mut out)
                    .with_context(|| format!("decompress {}", blob.path))?;
                out
            } else {
                blob.bytes.clone()
            };
            if exists && std::fs::symlink_metadata(&dest).is_ok_and(|m| m.is_symlink()) {
                let _ = std::fs::remove_file(&dest);
            }
            write_whole(&dest, &bytes)?;
        }
        written += 1;
    }
    Ok(written)
}

/// Write `bytes` to `dest` whole: aside first (a hidden sibling a reader
/// leaves out), then renamed onto it, so that nobody reads it half-written.
fn write_whole(dest: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let name = dest
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let aside = dest.with_file_name(format!(".{name}.{}.part", std::process::id()));
    std::fs::write(&aside, bytes).with_context(|| format!("write {}", aside.display()))?;
    std::fs::rename(&aside, dest).map_err(|e| {
        let _ = std::fs::remove_file(&aside);
        anyhow::anyhow!("write {}: {e}", dest.display())
    })
}

/// Remove the file `path` (relative to `within`, itself relative to `root`)
/// a Runner said is gone: never outside `within`, never through a link, never
/// a directory. A file already missing is no error.
pub fn remove_confined(root: &Path, within: &Path, path: &str) -> anyhow::Result<()> {
    let rel = within.join(safe_relative(path)?);
    let mut at = root.to_path_buf();
    for component in rel.components() {
        at.push(component);
        match std::fs::symlink_metadata(&at) {
            Ok(m) if m.file_type().is_symlink() => {
                bail!("refusing to remove through the link {}", at.display())
            }
            Ok(_) => {}
            Err(_) => return Ok(()),
        }
    }
    if std::fs::symlink_metadata(&at).is_ok_and(|m| m.is_file()) {
        std::fs::remove_file(&at).with_context(|| format!("remove {}", at.display()))?;
    }
    Ok(())
}

/// Write what a Runner sent the daemon under `root`, confined to `within`
/// (relative to `root`): a Runner is not trusted with the daemon's disk.
/// A link is left out; a path outside `within` or one passing through a
/// symbolic link is refused, and nothing of the batch is written.
pub fn write_confined(root: &Path, within: &Path, blobs: &[FileBlob]) -> anyhow::Result<usize> {
    let blobs: Vec<FileBlob> = blobs
        .iter()
        .filter(|blob| {
            if blob.link.is_some() {
                warn!("a link a Runner shipped is left out: {}", blob.path);
            }
            blob.link.is_none()
        })
        .cloned()
        .collect();
    for blob in &blobs {
        if !safe_relative(&blob.path)?.starts_with(within) {
            bail!(
                "refusing a file a Runner shipped outside {}: {}",
                within.display(),
                blob.path
            );
        }
        confined(root, &blob.path)?;
    }
    write_all(root, &blobs)
}

/// `rel` under `root`, refused when it escapes `root` or passes through a
/// symbolic link: where a Runner may write in the daemon's disk.
pub(crate) fn confined(root: &Path, rel: &str) -> anyhow::Result<PathBuf> {
    let rel = safe_relative(rel)?;
    let mut at = root.to_path_buf();
    for component in rel.components() {
        at.push(component);
        if std::fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink()) {
            bail!(
                "refusing to write through the link {} a Runner named",
                at.display()
            );
        }
    }
    Ok(at)
}

/// `bytes` gzip-compressed.
pub fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    // Writing into a Vec does not fail.
    let _ = encoder.write_all(bytes);
    encoder.finish().unwrap_or_default()
}

/// A path the other end named, relative and never above its root.
fn safe_relative(path: &str) -> anyhow::Result<PathBuf> {
    let p = Path::new(path);
    if p.components().any(|c| {
        matches!(
            c,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    }) {
        bail!("refusing a shipped path outside its root: {path}");
    }
    Ok(p.to_path_buf())
}

/// `git -C dir <args>` with `env` added, its stdout trimmed, or its stderr,
/// in English: the daemon reads a refusal in it.
pub fn git(dir: &Path, args: &[&str], env: &[(String, String)]) -> anyhow::Result<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .output()
        .with_context(|| format!("run git {}", args.join(" ")))?;
    if !out.status.success() {
        bail!(
            "git {} failed in {}: {}",
            args.join(" "),
            dir.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The URL `repo` pushes to: its `origin`'s.
pub fn push_url(repo: &Path) -> Option<String> {
    git(repo, &["remote", "get-url", "--push", "origin"], &[])
        .ok()
        .filter(|u| !u.is_empty())
}

/// Where a secondary repository is cloned from on the other end: its
/// `origin` when `sha` is known to be there, its own path otherwise (a Runner
/// on the same machine).
pub fn secondary_url(repo: &Path, sha: &str) -> String {
    if let Some(url) = push_url(repo) {
        let on_origin = git(repo, &["branch", "-r", "--contains", sha], &[])
            .map(|out| out.lines().any(|l| l.trim().starts_with("origin/")))
            .unwrap_or(false);
        if on_origin {
            return url;
        }
    }
    repo.to_string_lossy().to_string()
}

/// Push `branch` of `worktree` to `url`.
pub fn push_branch(
    worktree: &Path,
    url: &str,
    branch: &str,
    env: &[(String, String)],
) -> anyhow::Result<()> {
    let refspec = format!("refs/heads/{branch}:refs/heads/{branch}");
    git(worktree, &["push", "--quiet", url, &refspec], env).map(|_| ())
}

/// Delete `branch` from `url`, pushing from `repo`.
pub fn delete_remote_branch(
    repo: &Path,
    url: &str,
    branch: &str,
    env: &[(String, String)],
) -> anyhow::Result<()> {
    let refspec = format!(":refs/heads/{branch}");
    git(repo, &["push", "--quiet", url, &refspec], env).map(|_| ())
}

/// Fetch `branch` from `url` and move `worktree` to it: a fast-forward, or
/// a hard reset when the two diverged (the Runner's branch is authoritative).
/// The commit the worktree is at.
pub fn follow_branch(
    worktree: &Path,
    url: &str,
    branch: &str,
    env: &[(String, String)],
) -> anyhow::Result<String> {
    git(
        worktree,
        &["fetch", "--quiet", url, &format!("refs/heads/{branch}")],
        env,
    )?;
    let fetched = git(worktree, &["rev-parse", "FETCH_HEAD"], &[])?;
    if git(worktree, &["merge", "--ff-only", "--quiet", &fetched], &[]).is_err() {
        warn!(
            "{} diverged from {url} {branch}: reset to the Runner's {fetched}",
            worktree.display()
        );
        git(worktree, &["reset", "--hard", "--quiet", &fetched], &[])?;
    }
    Ok(fetched)
}

/// Fetch `branch` from `url` into the local branch of the same name of
/// `repo` (not checked out there).
pub fn fetch_branch(
    repo: &Path,
    url: &str,
    branch: &str,
    env: &[(String, String)],
) -> anyhow::Result<()> {
    let refspec = format!("+refs/heads/{branch}:refs/heads/{branch}");
    git(repo, &["fetch", "--quiet", url, &refspec], env).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_over_the_shipped_limit_is_left_out_and_the_others_collected() {
        let from = tempfile::tempdir().unwrap();
        let dir = from.path().join("a");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("small.md"), "kept").unwrap();
        let big = std::fs::File::create(dir.join("big.bin")).unwrap();
        big.set_len(MAX_SHIPPED_BYTES + 1024 * 1024).unwrap();
        let blobs = collect(from.path(), &dir, &|_| false);
        let paths: Vec<&str> = blobs.iter().map(|b| b.path.as_str()).collect();
        assert_eq!(paths, vec!["a/small.md"]);
        assert!(collect_dereferenced(from.path(), &dir.join("big.bin")).is_empty());
    }

    #[test]
    fn blobs_round_trip_with_their_links_and_compression() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let dir = from.path().join("a");
        std::fs::create_dir_all(dir.join("_input")).unwrap();
        std::fs::write(dir.join("_input/output.md"), "prompt").unwrap();
        std::fs::write(dir.join("kept.md"), "from daemon").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("kept.md", dir.join("link")).unwrap();
        let mut blobs = collect(from.path(), &dir, &|rel| rel.starts_with("_input"));
        blobs.push(gzip_blob(&dir.join("kept.md"), "t/one.jsonl").unwrap());

        std::fs::create_dir_all(to.path().join("a")).unwrap();
        std::fs::write(to.path().join("a/kept.md"), "on runner").unwrap();
        write_all(to.path(), &blobs).unwrap();
        assert_eq!(
            std::fs::read_to_string(to.path().join("a/_input/output.md")).unwrap(),
            "prompt"
        );
        assert_eq!(
            std::fs::read_to_string(to.path().join("a/kept.md")).unwrap(),
            "on runner",
            "an existing file is kept unless the blob overwrites"
        );
        assert_eq!(
            std::fs::read_to_string(to.path().join("t/one.jsonl")).unwrap(),
            "from daemon"
        );
        #[cfg(unix)]
        assert_eq!(
            std::fs::read_link(to.path().join("a/link")).unwrap(),
            PathBuf::from("kept.md")
        );
    }

    #[test]
    fn what_a_runner_ships_stays_where_it_may_write() {
        let root = tempfile::tempdir().unwrap();
        let within = Path::new(".pdo/runs/r/worktree/.pdo/artifacts");
        let blob = |path: &str, link: Option<&str>| FileBlob {
            path: path.into(),
            bytes: b"x".to_vec(),
            gzip: false,
            link: link.map(String::from),
            overwrite: true,
            dir: false,
        };
        let ok = blob(".pdo/runs/r/worktree/.pdo/artifacts/n/iter-1/out.md", None);
        assert_eq!(write_confined(root.path(), within, &[ok]).unwrap(), 1);
        let hook = blob(".git/hooks/post-checkout", None);
        assert!(write_confined(root.path(), within, &[hook]).is_err());
        let link = blob(".pdo/runs/r/worktree/.pdo/artifacts/n/x", Some("/home"));
        assert_eq!(write_confined(root.path(), within, &[link]).unwrap(), 0);
        assert!(!root.path().join(within).join("n/x").exists());
        #[cfg(unix)]
        {
            let planted = root.path().join(within).join("planted");
            std::os::unix::fs::symlink("/tmp", &planted).unwrap();
            let through = blob(".pdo/runs/r/worktree/.pdo/artifacts/planted/evil", None);
            assert!(write_confined(root.path(), within, &[through]).is_err());
        }
    }

    #[test]
    fn a_file_written_again_is_replaced_whole_and_leaves_nothing_aside() {
        let root = tempfile::tempdir().unwrap();
        let blob = |text: &str| FileBlob {
            path: "live/status.md".into(),
            bytes: text.as_bytes().to_vec(),
            gzip: false,
            link: None,
            overwrite: true,
            dir: false,
        };
        write_all(root.path(), &[blob("one")]).unwrap();
        write_all(root.path(), &[blob("two")]).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.path().join("live/status.md")).unwrap(),
            "two"
        );
        let names: Vec<String> = std::fs::read_dir(root.path().join("live"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["status.md"]);
    }

    #[test]
    fn a_file_said_gone_is_removed_only_within_its_folder() {
        let root = tempfile::tempdir().unwrap();
        let within = Path::new("a/live");
        std::fs::create_dir_all(root.path().join(within)).unwrap();
        std::fs::write(root.path().join("a/live/old.md"), "x").unwrap();
        std::fs::write(root.path().join("a/kept.md"), "x").unwrap();
        remove_confined(root.path(), within, "old.md").unwrap();
        assert!(!root.path().join("a/live/old.md").exists());
        assert!(remove_confined(root.path(), within, "../kept.md").is_err());
        assert!(root.path().join("a/kept.md").exists());
        remove_confined(root.path(), within, "never.md").unwrap();
    }

    #[test]
    fn a_path_escaping_its_root_is_refused() {
        let to = tempfile::tempdir().unwrap();
        let blob = FileBlob {
            path: "../evil".into(),
            bytes: b"x".to_vec(),
            gzip: false,
            link: None,
            overwrite: true,
            dir: false,
        };
        assert!(write_all(to.path(), &[blob]).is_err());
    }
}
