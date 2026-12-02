//! The default branche source of a repository, read from its refs (the pure
//! rule lives in [`crate::domain::default_source`]). Local reads only: the
//! fetch that makes the tracking refs fresh is the caller's (New Run at its
//! opening, the create path before the cut).

use std::path::Path;
use std::process::Command;

use crate::domain::default_source::{default_source as rule, DefaultSource, RefFacts};

use super::branches::git_remote_names;
use super::repository::ref_exists;

struct RepoFacts<'a> {
    repo: &'a Path,
}

fn git_line(repo: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(repo)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let line = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!line.is_empty()).then_some(line)
}

impl RefFacts for RepoFacts<'_> {
    fn remote(&self) -> Option<String> {
        let remotes = git_remote_names(self.repo).ok()?;
        if remotes.iter().any(|r| r == "origin") {
            return Some("origin".to_string());
        }
        match remotes.as_slice() {
            [only] => Some(only.clone()),
            _ => None,
        }
    }

    fn remote_head(&self, remote: &str) -> Option<String> {
        git_line(
            self.repo,
            &[
                "symbolic-ref",
                "--quiet",
                "--short",
                &format!("refs/remotes/{remote}/HEAD"),
            ],
        )
        // A HEAD left pointing at a pruned branch names nothing to cut from.
        .filter(|name| ref_exists(self.repo, &format!("refs/remotes/{name}")))
    }

    fn has_ref(&self, fullref: &str) -> bool {
        ref_exists(self.repo, fullref)
    }

    fn head_branch(&self) -> Option<String> {
        git_line(self.repo, &["symbolic-ref", "--quiet", "--short", "HEAD"])
    }
}

/// The default branche source of `repo`, `fixed` being the branch it fixes in
/// the Projet of the Run, with the count of commits it has over the local
/// branch of the same name, and its tip's date and subject.
pub fn default_source(repo: &Path, fixed: Option<&str>) -> DefaultSource {
    let mut source = rule(&RepoFacts { repo }, fixed);
    if let Some(local) = source.local.as_deref() {
        source.ahead_of_local = git_line(
            repo,
            &[
                "rev-list",
                "--count",
                &format!("refs/heads/{local}..{}", source.name),
            ],
        )
        .and_then(|n| n.parse().ok());
    }
    if let Some(line) = git_line(
        repo,
        &["log", "-1", "--format=%cI%x09%s", &source.name, "--"],
    ) {
        let (at, subject) = line.split_once('\t').unwrap_or((line.as_str(), ""));
        source.last_commit_at = Some(at.to_string());
        source.last_commit_subject = (!subject.is_empty()).then(|| subject.to_string());
    }
    source
}
