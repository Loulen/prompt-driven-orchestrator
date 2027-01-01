//! The git of the **Point de reprise** (ADR-0133): a node's work in progress
//! committed on top of its working directory's HEAD without touching its
//! index, branch or files, pushed on a hidden ref; restored on another clone;
//! deleted from the remote at the Run's end.

use std::path::Path;

use anyhow::Context;
use tracing::info;

use pdo_workspace::adapters::git::manifest::materialized_paths;
use pdo_workspace::adapters::git::retention::unheld_commits;
use pdo_workspace::domain::worktree_layout::{RUN_ARTIFACTS_RELATIVE, SESSION_PROMPTS_RELATIVE};

use super::files::git;
use crate::domain::contract::{CloneCommit, CloneState};
use crate::domain::resume_point::{folder_of_ref, is_ref_of_run, refs_of_run, AsideQuery};

/// Who signs a resume point commit: it is on no branch, read by no person.
const IDENTITY: [(&str, &str); 4] = [
    ("GIT_AUTHOR_NAME", "PDO"),
    ("GIT_AUTHOR_EMAIL", "pdo@localhost"),
    ("GIT_COMMITTER_NAME", "PDO"),
    ("GIT_COMMITTER_EMAIL", "pdo@localhost"),
];

/// Commit everything `worktree` holds that git does not ignore (tracked and
/// untracked files) on top of its HEAD, through an index of its own: the
/// worktree's index, branch and files stay as they are. Left out, as a
/// delivery leaves them out: PDO's artifacts and prompts, and what
/// provisioning materialized (a secret it copied never reaches the remote).
/// The commit.
pub fn commit_work(worktree: &Path, message: &str) -> anyhow::Result<String> {
    let git_dir = git(worktree, &["rev-parse", "--absolute-git-dir"], &[])?;
    // An index of its own per commit: two turn ends of nodes sharing a
    // worktree may commit at once.
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let index = Path::new(&git_dir).join(format!(
        "pdo-resume-point-index-{}-{nanos}",
        std::process::id()
    ));
    let env = vec![(
        "GIT_INDEX_FILE".to_string(),
        index.to_string_lossy().into_owned(),
    )];
    let committed = (|| {
        // A copy of the worktree's index keeps git's stat cache: `add -A`
        // then rehashes only what changed.
        if std::fs::copy(Path::new(&git_dir).join("index"), &index).is_err() {
            git(worktree, &["read-tree", "HEAD"], &env)?;
        }
        git(worktree, &["add", "-A"], &env)?;
        let excluded = pdo_owned_paths(worktree)?;
        if !excluded.is_empty() {
            let mut args = vec!["reset".to_string(), "--quiet".into(), "--".into()];
            args.extend(excluded);
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            git(worktree, &args, &env)?;
        }
        let tree = git(worktree, &["write-tree"], &env)?;
        let head = git(worktree, &["rev-parse", "HEAD"], &[])?;
        let identity: Vec<(String, String)> = IDENTITY
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        git(
            worktree,
            &[
                "commit-tree",
                "--no-gpg-sign",
                &tree,
                "-p",
                &head,
                "-m",
                message,
            ],
            &identity,
        )
    })();
    let _ = std::fs::remove_file(&index);
    committed.context("commit the work in progress")
}

/// The paths a delivery leaves out of `worktree`, as literal pathspecs.
fn pdo_owned_paths(worktree: &Path) -> anyhow::Result<Vec<String>> {
    let mut paths = vec![
        RUN_ARTIFACTS_RELATIVE.to_string(),
        SESSION_PROMPTS_RELATIVE.to_string(),
    ];
    paths.extend(
        materialized_paths(worktree)?
            .into_iter()
            .map(|p| String::from_utf8_lossy(&p).into_owned()),
    );
    Ok(paths
        .into_iter()
        .map(|p| format!(":(top,literal){p}"))
        .collect())
}

/// Push `commit` to `url` as the hidden ref `git_ref`, over what it was.
pub fn push(
    worktree: &Path,
    url: &str,
    commit: &str,
    git_ref: &str,
    env: &[(String, String)],
) -> anyhow::Result<()> {
    let refspec = format!("+{commit}:{git_ref}");
    git(worktree, &["push", "--quiet", url, &refspec], env)
        .map(|_| ())
        .context("push the Point de reprise")
}

/// The hidden refs `url` holds among `refs`, with their commits.
fn listed(
    dir: &Path,
    url: &str,
    patterns: &[String],
    env: &[(String, String)],
) -> anyhow::Result<Vec<(String, String)>> {
    let mut args = vec!["ls-remote", "--quiet", url];
    args.extend(patterns.iter().map(String::as_str));
    let out = git(dir, &args, env)?;
    Ok(out
        .lines()
        .filter_map(|line| {
            let (sha, name) = line.split_once('\t')?;
            Some((name.trim().to_string(), sha.trim().to_string()))
        })
        .collect())
}

/// Put the newest of the hidden refs `refs` (on `url`) that carries
/// `worktree`'s HEAD into `worktree`: its branch moved to what the node had
/// committed itself, its files to what it left at its last turn end, its
/// untracked files untracked again. A ref that does not carry HEAD (a
/// delivery came after it) is older than the branch: left alone. The commit
/// restored, `None` when no ref applies.
pub fn restore(
    worktree: &Path,
    url: &str,
    refs: &[String],
    env: &[(String, String)],
) -> anyhow::Result<Option<String>> {
    if refs.is_empty() {
        return Ok(None);
    }
    let mut newest: Option<(i64, String)> = None;
    for (name, sha) in listed(worktree, url, refs, env)? {
        if !refs.contains(&name) {
            continue;
        }
        git(worktree, &["fetch", "--quiet", url, &name], env)
            .with_context(|| format!("fetch {name}"))?;
        let carries_head = git(
            worktree,
            &["merge-base", "--is-ancestor", "HEAD", &sha],
            &[],
        )
        .is_ok();
        if !carries_head {
            info!(
                "{}: {name} is older than the last delivered commit, left alone",
                worktree.display()
            );
            continue;
        }
        let at: i64 = git(worktree, &["log", "-1", "--format=%ct", &sha], &[])?
            .parse()
            .unwrap_or_default();
        if newest.as_ref().is_none_or(|(t, _)| at > *t) {
            newest = Some((at, sha));
        }
    }
    let Some((_, sha)) = newest else {
        return Ok(None);
    };
    git(
        worktree,
        &["reset", "--hard", "--quiet", &format!("{sha}^")],
        &[],
    )?;
    git(worktree, &["read-tree", "-u", "--reset", &sha], &[])?;
    git(worktree, &["reset", "--quiet"], &[])?;
    Ok(Some(sha))
}

/// What the Points de reprise of Run `run_id` on `url` hold that no branch
/// does, among those `query` names: the files their nodes had not committed,
/// from the run dir, and the commits they had not pushed. Read in `repo`, the
/// objects of those refs fetched there, its own refs left as they are. One no
/// longer on `url` holds nothing.
pub fn held_work(
    repo: &Path,
    url: &str,
    run_id: &str,
    query: &AsideQuery,
    env: &[(String, String)],
) -> anyhow::Result<CloneState> {
    let asked = |name: &String| query.held.contains(name) || query.worktree.contains(name);
    let points: Vec<(String, String)> = listed(repo, url, &[refs_of_run(run_id)], env)?
        .into_iter()
        .filter(|(name, _)| asked(name))
        .collect();
    let mut state = CloneState::default();
    if points.is_empty() {
        return Ok(state);
    }
    let names: Vec<&str> = points.iter().map(|(name, _)| name.as_str()).collect();
    fetch_objects(repo, url, &names, env).context("fetch the Points de reprise")?;
    let (mut counted, older): (Vec<_>, Vec<_>) = points
        .into_iter()
        .partition(|(name, _)| query.held.contains(name));
    let mut newest: Option<(i64, (String, String))> = None;
    for (name, sha) in older {
        let carries_head = query.head.as_deref().is_none_or(|head| {
            git(repo, &["merge-base", "--is-ancestor", head, &sha], &[]).is_ok()
        });
        let at: i64 = git(repo, &["log", "-1", "--format=%ct", &sha], &[])?.parse()?;
        if carries_head && newest.as_ref().is_none_or(|(t, _)| at > *t) {
            newest = Some((at, (name, sha)));
        }
    }
    counted.extend(newest.map(|(_, point)| point));
    let mut bases = Vec::new();
    for (name, sha) in counted {
        let folder = folder_of_ref(run_id, &name).unwrap_or_default();
        let base = git(repo, &["rev-parse", &format!("{sha}^")], &[])?;
        let changed = ["diff-tree", "-r", "-z", "--name-only", "--no-renames"];
        let files = git(repo, &[&changed[..], &[&base, &sha]].concat(), &[])?;
        // The Run's own `.pdo/` is its plumbing, never part of its work.
        let files = files
            .split('\0')
            .filter(|path| !path.is_empty() && !path.starts_with(".pdo/"))
            .map(|path| format!("{folder}{path}"));
        for file in files {
            if !state.files.contains(&file) {
                state.files.push(file);
            }
        }
        bases.push((name, base));
    }
    state.commits = commits_held_nowhere(repo, &bases, &query.pushed)?;
    if !state.commits.is_empty() {
        // An agent pushes its commits itself, to the branch it wants: only the
        // remote knows it, asked when something looks lost.
        let heads = branch_heads(repo, url, env).context("read the branches of the remote")?;
        let pushed = [&query.pushed[..], &heads].concat();
        state.commits = commits_held_nowhere(repo, &bases, &pushed)?;
    }
    Ok(state)
}

/// The commits of `bases`, the heads the Points de reprise named beside them
/// were taken on, that neither `repo` nor `pushed` holds, each once.
fn commits_held_nowhere(
    repo: &Path,
    bases: &[(String, String)],
    pushed: &[String],
) -> anyhow::Result<Vec<CloneCommit>> {
    let mut found: Vec<CloneCommit> = Vec::new();
    for (name, base) in bases {
        let commits = unheld_commits(repo, base, pushed)
            .map_err(|why| anyhow::anyhow!("the commits of {name}: {}", why.trim()))?;
        for (sha, subject) in commits {
            if !found.iter().any(|c| c.sha == sha) {
                found.push(CloneCommit { sha, subject });
            }
        }
    }
    Ok(found)
}

/// The commit of every branch of `url`, fetched into `repo`.
fn branch_heads(repo: &Path, url: &str, env: &[(String, String)]) -> anyhow::Result<Vec<String>> {
    let heads = listed(repo, url, &["refs/heads/*".to_string()], env)?;
    let mut heads: Vec<String> = heads.into_iter().map(|(_, sha)| sha).collect();
    heads.sort();
    heads.dedup();
    if !heads.is_empty() {
        // By commit: thousands of branches asked by name take git seconds.
        let commits: Vec<&str> = heads.iter().map(String::as_str).collect();
        fetch_objects(repo, url, &commits, env)?;
    }
    Ok(heads)
}

/// Fetch what `refs` of `url`, names or commits, hold into `repo`: no ref of
/// it is written, nor the date of its last fetch.
fn fetch_objects(
    repo: &Path,
    url: &str,
    refs: &[&str],
    env: &[(String, String)],
) -> anyhow::Result<()> {
    let quietly = ["--quiet", "--no-tags", "--no-write-fetch-head"];
    let args = [&["fetch"], &quietly[..], &[url], refs].concat();
    git(repo, &args, env).map(|_| ())
}

/// Delete every hidden ref of Run `run_id` from `url`, pushing from `repo`.
/// How many there were.
pub fn delete_run(
    repo: &Path,
    url: &str,
    run_id: &str,
    env: &[(String, String)],
) -> anyhow::Result<usize> {
    let refs: Vec<String> = listed(repo, url, &[refs_of_run(run_id)], env)?
        .into_iter()
        .map(|(name, _)| name)
        .filter(|name| is_ref_of_run(run_id, name))
        .collect();
    if refs.is_empty() {
        return Ok(0);
    }
    let mut args = vec!["push".to_string(), "--quiet".into(), url.to_string()];
    args.extend(refs.iter().map(|r| format!(":{r}")));
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    git(repo, &args, env).context("delete the Points de reprise")?;
    Ok(refs.len())
}

#[cfg(test)]
mod tests;
