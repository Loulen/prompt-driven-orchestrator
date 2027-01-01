//! The git reads behind the **Travail retenu** of a Run (CONTEXT.md): which
//! branches hold a commit, the commits of a line of work, the paths a
//! worktree has not committed. Read in git at each call and stored nowhere;
//! the verdict is the run context's.

use std::path::Path;

use super::revisions::{is_safe_ref, run_git};

/// The local and remote-tracking branches whose history holds `commit`, by
/// full name (`refs/heads/…`, `refs/remotes/…`). `Err` says why git cannot
/// tell (an unknown commit, no repository), never an empty list for want of
/// an answer.
pub fn refs_containing(repo: &Path, commit: &str) -> Result<Vec<String>, String> {
    if !is_safe_ref(commit) {
        return Err(format!("`{commit}` is not a ref git can read"));
    }
    let out = run_git(
        repo,
        &[
            "for-each-ref",
            "--format=%(refname)",
            "--contains",
            commit,
            "refs/heads",
            "refs/remotes",
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&out)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect())
}

/// The commits `fork..head`, newest first: `(sha, subject)`.
pub fn commits_between(
    repo: &Path,
    fork: &str,
    head: &str,
) -> Result<Vec<(String, String)>, String> {
    for r in [fork, head] {
        if !is_safe_ref(r) {
            return Err(format!("`{r}` is not a ref git can read"));
        }
    }
    let out = run_git(
        repo,
        &["log", "--format=%H%x1f%s", &format!("{fork}..{head}"), "--"],
    )
    .map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&out)
        .lines()
        .filter_map(|line| line.split_once('\u{1f}'))
        .map(|(sha, subject)| (sha.to_string(), subject.to_string()))
        .collect())
}

/// The paths `worktree` has not committed: staged, modified, deleted, and
/// untracked files git does not ignore, relative to the worktree; the Run's
/// own `.pdo/` left out (its plumbing, never part of its work).
pub fn uncommitted_paths(worktree: &Path) -> Result<Vec<String>, String> {
    let out = run_git(
        worktree,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--no-renames",
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(out
        .split(|b| *b == 0)
        .filter(|entry| entry.len() > 3)
        .map(|entry| String::from_utf8_lossy(&entry[3..]).into_owned())
        .filter(|path| !path.starts_with(".pdo/"))
        .collect())
}

/// The commits of `worktree`'s `HEAD` that no remote-tracking branch nor tag
/// holds, nor any of `pushed` (the commits the daemon knows were pushed, a Runner
/// pushing by URL without moving its remote-tracking branches), newest
/// first: `(sha, subject)`. A commit of `pushed` the repository does not
/// know is left out; `Err` says why git cannot tell.
pub fn unpushed_commits(
    worktree: &Path,
    pushed: &[String],
) -> Result<Vec<(String, String)>, String> {
    commits_outside(worktree, "HEAD", &["--remotes", "--tags"], pushed)
}

/// The commits of `head` that no branch of `repo`, local or remote-tracking,
/// nor tag holds, nor any of `pushed`, as [`unpushed_commits`] tells them. The
/// branch of an isolated node (`pdo/sub-…`) holds nothing: it goes with its
/// Run.
pub fn unheld_commits(
    repo: &Path,
    head: &str,
    pushed: &[String],
) -> Result<Vec<(String, String)>, String> {
    if !is_safe_ref(head) {
        return Err(format!("`{head}` is not a ref git can read"));
    }
    let held = ["--exclude=pdo/sub-*", "--branches", "--remotes", "--tags"];
    commits_outside(repo, head, &held, pushed)
}

/// The commits of `head` in `dir` that neither the refs `held` selects nor
/// `pushed` hold.
fn commits_outside(
    dir: &Path,
    head: &str,
    held: &[&str],
    pushed: &[String],
) -> Result<Vec<(String, String)>, String> {
    let known = known_commits(dir, pushed)?;
    let mut args = vec!["log", "--format=%H%x1f%s", head, "--not"];
    args.extend(held);
    args.extend(known.iter().map(String::as_str));
    args.push("--");
    let out = run_git(dir, &args).map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&out)
        .lines()
        .filter_map(|line| line.split_once('\u{1f}'))
        .map(|(sha, subject)| (sha.to_string(), subject.to_string()))
        .collect())
}

/// The commits of `shas` the repository of `dir` knows, asked in one git: they
/// may be every branch of a remote.
fn known_commits(dir: &Path, shas: &[String]) -> Result<Vec<String>, String> {
    let safe: Vec<&str> = shas
        .iter()
        .map(String::as_str)
        .filter(|sha| is_safe_ref(sha))
        .collect();
    if safe.is_empty() {
        return Ok(Vec::new());
    }
    let args = [&["rev-list", "--no-walk", "--ignore-missing"], &safe[..]].concat();
    let out = run_git(dir, &args).map_err(|e| e.to_string())?;
    let known = String::from_utf8_lossy(&out);
    Ok(known.lines().map(str::to_string).collect())
}
