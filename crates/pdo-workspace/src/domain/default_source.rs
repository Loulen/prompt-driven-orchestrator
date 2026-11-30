//! The **branche source par défaut** of a repository (CONTEXT.md § *Branche
//! source*, ADR draft-la-branche-source-par-defaut-est-distante): what a Run
//! is cut from when nobody chose a branch.
//!
//! In order: the branch the repository fixes in the Projet of the Run (its
//! tracking ref first), else the default branch of its remote (`origin/HEAD`,
//! a tracking ref), else — without a remote — the local HEAD, signalled. The
//! rule is pure: the git adapter reads the refs it asks about
//! (`adapters::git::default_source`), and New Run, `POST /runs` and
//! `pdo run create --project` all read the answer from there.

use serde::Serialize;
use ts_rs::TS;

/// Where the default branche source comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "DefaultSourceKind")]
#[serde(rename_all = "snake_case")]
pub enum DefaultSourceKind {
    /// The branch the repository fixes in the Projet.
    Fixed,
    /// The default branch of the remote (`origin/HEAD`).
    Remote,
    /// No remote default to read (no remote, or one naming no default
    /// branch): the local HEAD.
    LocalHead,
}

/// The default branche source of a repository, as `GET /repos/branches`
/// answers it beside the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct DefaultSource {
    /// The ref the Run is cut from, posted verbatim as `source_branch`:
    /// `origin/main`, `origin/develop`, a local `develop` without tracking
    /// ref, or the local HEAD's branch (`main`, `HEAD` when detached).
    pub name: String,
    pub kind: DefaultSourceKind,
    /// The local branch of the same name, when there is one and `name` is a
    /// tracking ref: what the person would otherwise have launched from.
    pub local: Option<String>,
    /// Commits `name` has that `local` does not, as of the last fetch.
    pub ahead_of_local: Option<u32>,
    /// The committer date of `name`'s tip (ISO 8601), as the branch list
    /// gives it: the quick pick's Default row shows its age like any row.
    pub last_commit_at: Option<String>,
    /// The subject of `name`'s tip.
    pub last_commit_subject: Option<String>,
}

/// What the rule needs to know about the repository's refs.
pub trait RefFacts {
    /// The remote the default is read from: `origin`, else the only remote;
    /// `None` without one.
    fn remote(&self) -> Option<String>;
    /// The branch `<remote>/HEAD` points at, as a short tracking name
    /// (`origin/main`), when it is set.
    fn remote_head(&self, remote: &str) -> Option<String>;
    /// Whether the full ref (`refs/heads/x`, `refs/remotes/origin/x`) exists.
    fn has_ref(&self, fullref: &str) -> bool;
    /// The branch the local HEAD is on; `None` when detached.
    fn head_branch(&self) -> Option<String>;
}

/// The default branche source of a repository, `fixed` being the branch it
/// fixes in the Projet of the Run, if any. `ahead_of_local` is left `None`:
/// counting commits is the adapter's.
pub fn default_source(facts: &dyn RefFacts, fixed: Option<&str>) -> DefaultSource {
    let remote = facts.remote();
    if let Some(branch) = fixed.map(str::trim).filter(|b| !b.is_empty()) {
        return fixed_source(facts, remote.as_deref(), branch);
    }
    if let Some(remote) = remote.as_deref() {
        let head = facts.remote_head(remote).or_else(|| {
            ["main", "master"]
                .iter()
                .map(|b| format!("{remote}/{b}"))
                .find(|tracking| facts.has_ref(&format!("refs/remotes/{tracking}")))
        });
        if let Some(name) = head {
            let bare = name
                .strip_prefix(&format!("{remote}/"))
                .unwrap_or(&name)
                .to_string();
            return DefaultSource {
                local: facts.has_ref(&format!("refs/heads/{bare}")).then_some(bare),
                name,
                kind: DefaultSourceKind::Remote,
                ahead_of_local: None,
                last_commit_at: None,
                last_commit_subject: None,
            };
        }
    }
    DefaultSource {
        name: facts.head_branch().unwrap_or_else(|| "HEAD".to_string()),
        kind: DefaultSourceKind::LocalHead,
        local: None,
        ahead_of_local: None,
        last_commit_at: None,
        last_commit_subject: None,
    }
}

/// A branch fixed in the Projet: itself when it is a tracking ref, else its
/// tracking ref on the remote when there is one, else the local branch.
fn fixed_source(facts: &dyn RefFacts, remote: Option<&str>, branch: &str) -> DefaultSource {
    let fixed = |name: String, local: Option<String>| DefaultSource {
        name,
        kind: DefaultSourceKind::Fixed,
        local,
        ahead_of_local: None,
        last_commit_at: None,
        last_commit_subject: None,
    };
    if facts.has_ref(&format!("refs/remotes/{branch}")) {
        return fixed(branch.to_string(), None);
    }
    let local = facts
        .has_ref(&format!("refs/heads/{branch}"))
        .then(|| branch.to_string());
    if let Some(remote) = remote {
        let tracking = format!("{remote}/{branch}");
        if facts.has_ref(&format!("refs/remotes/{tracking}")) {
            return fixed(tracking, local);
        }
    }
    fixed(branch.to_string(), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Facts {
        remotes: Vec<&'static str>,
        head: Option<&'static str>,
        refs: Vec<&'static str>,
        head_branch: Option<&'static str>,
    }

    impl RefFacts for Facts {
        fn remote(&self) -> Option<String> {
            self.remotes
                .iter()
                .find(|r| **r == "origin")
                .or(match self.remotes.as_slice() {
                    [only] => Some(only),
                    _ => None,
                })
                .map(|r| r.to_string())
        }
        fn remote_head(&self, _remote: &str) -> Option<String> {
            self.head.map(str::to_string)
        }
        fn has_ref(&self, fullref: &str) -> bool {
            self.refs.contains(&fullref)
        }
        fn head_branch(&self) -> Option<String> {
            self.head_branch.map(str::to_string)
        }
    }

    #[test]
    fn without_a_choice_the_default_branch_of_the_remote() {
        let facts = Facts {
            remotes: vec!["origin"],
            head: Some("origin/main"),
            refs: vec!["refs/heads/main", "refs/remotes/origin/main"],
            head_branch: Some("feature"),
        };
        let source = default_source(&facts, None);
        assert_eq!(source.name, "origin/main");
        assert_eq!(source.kind, DefaultSourceKind::Remote);
        assert_eq!(source.local.as_deref(), Some("main"));
    }

    #[test]
    fn a_remote_without_head_falls_back_on_its_main_then_master() {
        let facts = Facts {
            remotes: vec!["upstream"],
            refs: vec!["refs/remotes/upstream/master"],
            ..Facts::default()
        };
        let source = default_source(&facts, None);
        assert_eq!(source.name, "upstream/master");
        assert_eq!(source.local, None);
    }

    #[test]
    fn a_fixed_branch_is_cut_from_its_tracking_ref_else_as_it_is() {
        let facts = Facts {
            remotes: vec!["origin"],
            head: Some("origin/main"),
            refs: vec![
                "refs/heads/develop",
                "refs/remotes/origin/develop",
                "refs/heads/local-only",
            ],
            ..Facts::default()
        };
        let develop = default_source(&facts, Some(" develop "));
        assert_eq!(develop.name, "origin/develop");
        assert_eq!(develop.kind, DefaultSourceKind::Fixed);
        assert_eq!(develop.local.as_deref(), Some("develop"));
        assert_eq!(
            default_source(&facts, Some("origin/develop")).name,
            "origin/develop"
        );
        assert_eq!(
            default_source(&facts, Some("local-only")).name,
            "local-only"
        );
    }

    #[test]
    fn without_a_remote_the_local_head_signalled() {
        let facts = Facts {
            refs: vec!["refs/heads/main"],
            head_branch: Some("main"),
            ..Facts::default()
        };
        let source = default_source(&facts, None);
        assert_eq!(source.name, "main");
        assert_eq!(source.kind, DefaultSourceKind::LocalHead);
        let detached = Facts::default();
        assert_eq!(default_source(&detached, None).name, "HEAD");
    }

    #[test]
    fn two_remotes_without_origin_name_no_default() {
        let facts = Facts {
            remotes: vec!["a", "b"],
            refs: vec!["refs/remotes/a/main"],
            head_branch: Some("main"),
            ..Facts::default()
        };
        assert_eq!(
            default_source(&facts, None).kind,
            DefaultSourceKind::LocalHead
        );
    }
}
