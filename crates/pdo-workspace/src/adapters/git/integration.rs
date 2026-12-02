//! Whether the commits `fork..head` reached their source branch, read in git
//! at each call and stored nowhere (the Fusion of a Run, CONTEXT.md « État de
//! fusion d'un Run »). By ancestry first (a merge commit, a fast-forward), then
//! by patch equivalence (`git patch-id --stable`): a squash is one commit of
//! the source whose patch is the whole work's, a rebase a commit of the source
//! equivalent to each commit of the work.
//!
//! Costly: a few `git` processes and, past the ancestry, the patches of every
//! commit the source gained since the work forked. Call it from a route or a
//! task, never from a hook.

use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::domain::integration::Integration;

use super::revisions::{is_safe_ref, rev_parse, run_git};

/// What became of `fork..head` in `source`, inside `repo`. `Err` names why git
/// cannot tell: the repository is gone, or a commit or the source branch does
/// not resolve in it (a branch deleted, a commit collected). Never
/// [`Integration::NotIntegrated`] for want of an answer.
pub fn integration(
    repo: &Path,
    fork: &str,
    head: &str,
    source: &str,
) -> Result<Integration, String> {
    if !repo.is_dir() {
        return Err(format!("repository {} not found", repo.display()));
    }
    for r in [fork, head, source] {
        if !is_safe_ref(r) {
            return Err(format!("`{r}` is not a ref git can read"));
        }
    }
    let head = rev_parse(repo, head).ok_or_else(|| format!("commit {head} not found"))?;
    let fork = rev_parse(repo, fork).ok_or_else(|| format!("fork point {fork} not found"))?;
    // Before the source: a work without commit has nothing to merge, even once
    // its source branch is deleted.
    if git_text(repo, &["rev-list", "--count", &format!("{fork}..{head}")])? == "0" {
        return Ok(Integration::NoCommits);
    }
    let tip = rev_parse(repo, source).ok_or_else(|| format!("source branch {source} not found"))?;
    if is_ancestor(repo, &head, &tip) {
        return Ok(Integration::Integrated {
            at: commit_date(repo, &integrating_commit(repo, &head, &tip)?)?,
        });
    }
    let Ok(base) = git_text(repo, &["merge-base", &head, &tip]) else {
        return Ok(Integration::NotIntegrated);
    };
    by_patch_equivalence(repo, &base, &head, &tip)
}

/// The commit that brought `head`, an ancestor of `tip`, into the source: the
/// first commit of the source's first-parent line that descends from `head`,
/// unless that commit's first parent is `head` itself (a fast-forward, maybe
/// followed by other work): then `head`.
fn integrating_commit(repo: &Path, head: &str, tip: &str) -> Result<String, String> {
    let line = git_text(
        repo,
        &[
            "rev-list",
            "--first-parent",
            "--ancestry-path",
            "--reverse",
            &format!("{head}..{tip}"),
        ],
    )?;
    let Some(first) = line.lines().next() else {
        return Ok(head.to_string());
    };
    let first_parent = rev_parse(repo, &format!("{first}^1"));
    Ok(if first_parent.as_deref() == Some(head) {
        head.to_string()
    } else {
        first.to_string()
    })
}

/// A squash (one commit of `base..tip` carrying the whole of `base..head`),
/// else a rebase (every commit of `base..head` has its equivalent in
/// `base..tip`); the date of the equivalent commit, the latest after a rebase.
fn by_patch_equivalence(
    repo: &Path,
    base: &str,
    head: &str,
    tip: &str,
) -> Result<Integration, String> {
    let source = patch_ids(repo, &log_patches(repo, &format!("{base}..{tip}"))?)?;
    if source.is_empty() {
        return Ok(Integration::NotIntegrated);
    }
    let by_patch: HashMap<&str, &str> = source
        .iter()
        .map(|(patch, commit)| (patch.as_str(), commit.as_str()))
        .collect();
    let whole = run_git(
        repo,
        &[
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--no-renames",
            base,
            head,
        ],
    )
    .map_err(|e| e.to_string())?;
    if let Some((patch, _)) = patch_ids(repo, &whole)?.first() {
        if let Some(commit) = by_patch.get(patch.as_str()) {
            return Ok(Integration::Integrated {
                at: commit_date(repo, commit)?,
            });
        }
    }
    let work = patch_ids(repo, &log_patches(repo, &format!("{base}..{head}"))?)?;
    let equivalents: Option<Vec<&str>> = work
        .iter()
        .map(|(patch, _)| by_patch.get(patch.as_str()).copied())
        .collect();
    match equivalents {
        Some(commits) if !commits.is_empty() => {
            let mut dates = commits
                .into_iter()
                .map(|commit| commit_date(repo, commit))
                .collect::<Result<Vec<_>, _>>()?;
            dates.sort();
            Ok(Integration::Integrated {
                at: dates.pop().unwrap_or_default(),
            })
        }
        _ => Ok(Integration::NotIntegrated),
    }
}

/// The patches of the non-merge commits of `range`, as `git patch-id` reads
/// them.
fn log_patches(repo: &Path, range: &str) -> Result<Vec<u8>, String> {
    run_git(
        repo,
        &[
            "log",
            "-p",
            "--no-merges",
            "--no-color",
            "--no-ext-diff",
            "--no-renames",
            "--format=commit %H",
            range,
        ],
    )
    .map_err(|e| e.to_string())
}

/// `(patch id, commit)` of each patch of `patches`, by `git patch-id
/// --stable`; an empty patch has none.
fn patch_ids(repo: &Path, patches: &[u8]) -> Result<Vec<(String, String)>, String> {
    if patches.is_empty() {
        return Ok(Vec::new());
    }
    let mut child = Command::new("git")
        .args(["patch-id", "--stable"])
        .current_dir(repo)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("git patch-id: {e}"))?;
    // Fed from its own thread while the output is read here: written first, a
    // large input would fill the output pipe and both sides would wait forever.
    let stdin = child.stdin.take();
    let input = patches.to_vec();
    let writer = std::thread::spawn(move || match stdin {
        Some(mut stdin) => stdin.write_all(&input),
        None => Ok(()),
    });
    let out = child
        .wait_with_output()
        .map_err(|e| format!("git patch-id: {e}"))?;
    writer
        .join()
        .map_err(|_| "git patch-id: its input could not be written".to_string())?
        .map_err(|e| format!("git patch-id: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git patch-id: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(patch, commit)| (patch.to_string(), commit.to_string()))
        .collect())
}

fn is_ancestor(repo: &Path, ancestor: &str, descendant: &str) -> bool {
    run_git(repo, &["merge-base", "--is-ancestor", ancestor, descendant]).is_ok()
}

/// The commit date of `commit`, RFC 3339 in UTC.
fn commit_date(repo: &Path, commit: &str) -> Result<String, String> {
    let raw = git_text(repo, &["show", "-s", "--format=%cI", commit])?;
    chrono::DateTime::parse_from_rfc3339(&raw)
        .map(|date| {
            date.with_timezone(&chrono::Utc)
                .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
        })
        .map_err(|e| format!("commit date `{raw}` of {commit}: {e}"))
}

fn git_text(repo: &Path, args: &[&str]) -> Result<String, String> {
    run_git(repo, args)
        .map(|out| String::from_utf8_lossy(&out).trim().to_string())
        .map_err(|e| e.to_string())
}
