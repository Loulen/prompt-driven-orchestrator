//! The Run refs of a **writable secondary** repository (CORE-384): what the
//! Review compares when its repository selector is on a secondary.
//!
//! A secondary has no Run branch and no deliveries (ADR-0047: PDO does not
//! merge it back): its work is its **snapshot**, a detached worktree cut at the
//! pin's frozen SHA. Its refs are the fork point (the pin's SHA), the remote of
//! the base branch it was cut from (`origin/<branch>`, the default source, like
//! the primary's), that branch's local namesake, the snapshot's `HEAD` (its
//! commits — the « Run tip » of this repository) and the snapshot's working tree
//! while it exists (the default destination). The ids are the primary's, so a
//! URL and a comment keep one vocabulary.

use super::*;
use crate::domain::state::RepoPin;

fn plain(id: &str, kind: RefKind, label: String, git_ref: String, sha: Option<String>) -> RunRef {
    RunRef {
        id: id.to_string(),
        kind,
        label,
        git_ref,
        sha,
        node_id: None,
        node_name: None,
        iter: None,
    }
}

/// The refs of the secondary `pin`. `sha_of` resolves a git ref in the
/// secondary's repository; `head` is the snapshot's `HEAD` commit while the
/// snapshot exists; `worktree` is `Some` while it exists, carrying its
/// snapshot tree id (as for the primary's working tree).
pub fn collect_secondary(
    pin: &RepoPin,
    sha_of: &dyn Fn(&str) -> Option<String>,
    head: Option<&str>,
    worktree: Option<Option<&str>>,
) -> RunRefs {
    let mut refs = vec![plain(
        FORK_ID,
        RefKind::Fork,
        "Fork point".to_string(),
        pin.sha.clone(),
        Some(pin.sha.clone()),
    )];
    let mut upstream_listed = false;
    if let Some(upstream) = upstream_of(pin.base_branch.as_deref()) {
        if let Some(sha) = sha_of(&format!("refs/remotes/{upstream}")) {
            upstream_listed = true;
            refs.push(plain(
                UPSTREAM_ID,
                RefKind::Upstream,
                upstream.clone(),
                upstream,
                Some(sha),
            ));
        }
    }
    if let Some(local) = local_of(pin.base_branch.as_deref()) {
        if let Some(sha) = sha_of(&local) {
            let bare = local.strip_prefix("refs/heads/").unwrap_or(&local);
            refs.push(plain(
                LOCAL_SOURCE_ID,
                RefKind::Source,
                format!("{bare} (local)"),
                local.clone(),
                Some(sha),
            ));
        }
    }
    if let Some(head) = head {
        refs.push(plain(
            TIP_ID,
            RefKind::Tip,
            "Run tip".to_string(),
            head.to_string(),
            Some(head.to_string()),
        ));
    }
    let default_to = match worktree {
        Some(snapshot) => {
            refs.push(plain(
                WORKTREE_ID,
                RefKind::Worktree,
                "Working tree".to_string(),
                format!("repos/{}", pin.alias),
                snapshot.map(str::to_string),
            ));
            WORKTREE_ID
        }
        None => TIP_ID,
    };
    RunRefs {
        refs,
        deliveries: Vec::new(),
        default_from: if upstream_listed {
            UPSTREAM_ID
        } else {
            FORK_ID
        },
        default_to,
    }
}

/// Resolve a stable ref id against the secondary `pin` (`head`: its snapshot's
/// `HEAD` while it exists). A node's or a live branch's id is `Unknown`: a
/// secondary has none. Pure: no git call.
pub fn resolve_secondary_id(pin: &RepoPin, head: Option<&str>, id: &str) -> Resolved {
    match id {
        FORK_ID => Resolved::Git(pin.sha.clone()),
        TIP_ID => head.map_or(Resolved::Unknown, |h| Resolved::Git(h.to_string())),
        UPSTREAM_ID => upstream_of(pin.base_branch.as_deref()).map_or(Resolved::Unknown, |u| {
            Resolved::Git(format!("refs/remotes/{u}"))
        }),
        LOCAL_SOURCE_ID => {
            local_of(pin.base_branch.as_deref()).map_or(Resolved::Unknown, Resolved::Git)
        }
        WORKTREE_ID => Resolved::Worktree,
        _ if id.starts_with("node:") || id.starts_with("live:") => Resolved::Unknown,
        _ => Resolved::NotAnId,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pin(base: Option<&str>) -> RepoPin {
        RepoPin {
            repo: "/work/pdo-ext".into(),
            alias: "pdo-ext".into(),
            sha: "5ec0nd0".into(),
            base_branch: base.map(str::to_string),
            read_only: false,
        }
    }

    #[test]
    fn a_secondary_offers_its_remote_its_fork_its_head_and_its_working_tree() {
        let sha_of = |r: &str| -> Option<String> {
            match r {
                "refs/remotes/origin/main" => Some("0r1g1n".into()),
                "refs/heads/main" => Some("10ca1".into()),
                _ => None,
            }
        };
        let refs = collect_secondary(
            &pin(Some("origin/main")),
            &sha_of,
            Some("bead"),
            Some(Some("7ree")),
        );
        let ids: Vec<&str> = refs.refs.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, vec!["fork", "upstream", "source", "tip", "worktree"]);
        assert_eq!(refs.refs[0].sha.as_deref(), Some("5ec0nd0"));
        assert_eq!(refs.refs[1].label, "origin/main");
        assert_eq!(refs.refs[2].label, "main (local)");
        assert_eq!(refs.refs[3].sha.as_deref(), Some("bead"));
        assert_eq!(refs.refs[4].sha.as_deref(), Some("7ree"));
        assert_eq!(refs.default_from, "upstream");
        assert_eq!(refs.default_to, "worktree");
        assert!(refs.deliveries.is_empty());
    }

    #[test]
    fn without_a_base_branch_nor_a_snapshot_only_the_fork_point_is_left() {
        let refs = collect_secondary(&pin(None), &|_| Some("x".into()), None, None);
        let ids: Vec<&str> = refs.refs.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, vec!["fork"]);
        assert_eq!(refs.default_from, "fork");
        assert_eq!(refs.default_to, "tip");
    }

    #[test]
    fn a_secondary_resolves_the_primary_vocabulary_but_no_node_ref() {
        let p = pin(Some("main"));
        let r = |id: &str| resolve_secondary_id(&p, Some("bead"), id);
        assert_eq!(r("fork"), Resolved::Git("5ec0nd0".into()));
        assert_eq!(r("tip"), Resolved::Git("bead".into()));
        assert_eq!(
            r("upstream"),
            Resolved::Git("refs/remotes/origin/main".into())
        );
        assert_eq!(r("source"), Resolved::Git("refs/heads/main".into()));
        assert_eq!(r("worktree"), Resolved::Worktree);
        assert_eq!(r("node:impl:1:after"), Resolved::Unknown);
        assert_eq!(r("live:impl"), Resolved::Unknown);
        assert_eq!(r("HEAD~1"), Resolved::NotAnId);
        assert_eq!(resolve_secondary_id(&p, None, "tip"), Resolved::Unknown);
        assert_eq!(
            resolve_secondary_id(&pin(None), None, "upstream"),
            Resolved::Unknown
        );
    }
}
