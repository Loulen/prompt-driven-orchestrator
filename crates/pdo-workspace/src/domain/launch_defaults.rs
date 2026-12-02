//! **Défauts de lancement** of a Projet (CONTEXT.md § *Rôle de dépôt*): the
//! repositories a Run launched in it receives when the launch names none.
//!
//! Each member repository has a **Rôle de dépôt**: the default primary (one),
//! **included by default** with its mode (read-only or writable), or nothing
//! (offered, unchecked). This is the one place the daemon resolves them: New
//! Run prechecks what the Projet's wire form carries (its `primary_repo` and
//! `included`, both written from here), and a creation naming the Projet
//! without a repository (`POST /runs`, `pdo run create --project`) receives
//! exactly the same.

use super::project::Project;

/// A member repository included by default in the Runs of its Projet, with
/// the mode it is mounted in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncludedRepo {
    pub path: String,
    /// Mounted read-only (cf. *Read-only opt-in*), else writable.
    pub read_only: bool,
}

/// The **Rôle de dépôt** of a member repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepoRole {
    /// The default primary repository: the target New Run preselects. One per
    /// Projet.
    Primary,
    /// Included by default, read-only or writable.
    Included { read_only: bool },
    /// Offered at launch, unchecked.
    NotIncluded,
}

/// What a launch in a Projet receives when it names no repository: its
/// default primary, then its included repositories in member order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchDefaults {
    pub primary: String,
    pub included: Vec<IncludedRepo>,
}

impl Project {
    /// The role of `path` in this Projet, compared verbatim (ADR-0033);
    /// `None` when it is not a member.
    pub fn role_of(&self, path: &str) -> Option<RepoRole> {
        if !self.has_member(path) {
            return None;
        }
        if self.default_primary() == Some(path) {
            return Some(RepoRole::Primary);
        }
        Some(self.included.iter().find(|repo| repo.path == path).map_or(
            RepoRole::NotIncluded,
            |repo| RepoRole::Included {
                read_only: repo.read_only,
            },
        ))
    }

    /// The repositories included by default, the primary aside, in member
    /// order. A mark left on a path that is no longer a member is ignored.
    pub fn default_included(&self) -> Vec<IncludedRepo> {
        self.members
            .iter()
            .filter_map(|member| match self.role_of(member) {
                Some(RepoRole::Included { read_only }) => Some(IncludedRepo {
                    path: member.clone(),
                    read_only,
                }),
                _ => None,
            })
            .collect()
    }

    /// The launch defaults of this Projet; `None` for a Projet without a
    /// member, which a launch naming no repository cannot run in.
    pub fn launch_defaults(&self) -> Option<LaunchDefaults> {
        Some(LaunchDefaults {
            primary: self.default_primary()?.to_string(),
            included: self.default_included(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(members: &[&str], included: &[(&str, bool)]) -> Project {
        let mut project = Project::named("p", "Alpha");
        project.members = members.iter().map(|m| m.to_string()).collect();
        project.included = included
            .iter()
            .map(|(path, read_only)| IncludedRepo {
                path: path.to_string(),
                read_only: *read_only,
            })
            .collect();
        project
    }

    #[test]
    fn a_projet_without_inclusion_launches_on_its_primary_alone() {
        let alpha = project(&["/r/web", "/r/api"], &[]);
        assert_eq!(
            alpha.launch_defaults(),
            Some(LaunchDefaults {
                primary: "/r/web".into(),
                included: vec![],
            })
        );
        assert_eq!(alpha.role_of("/r/api"), Some(RepoRole::NotIncluded));
        assert_eq!(alpha.role_of("/r/elsewhere"), None);
    }

    #[test]
    fn the_included_follow_the_member_order_with_their_mode() {
        let mut alpha = project(
            &["/r/web", "/r/api", "/r/docs", "/r/infra"],
            &[("/r/docs", true), ("/r/api", false)],
        );
        alpha.primary_repo = Some("/r/web".into());
        assert_eq!(
            alpha.launch_defaults().unwrap().included,
            vec![
                IncludedRepo {
                    path: "/r/api".into(),
                    read_only: false
                },
                IncludedRepo {
                    path: "/r/docs".into(),
                    read_only: true
                },
            ]
        );
        assert_eq!(
            alpha.role_of("/r/docs"),
            Some(RepoRole::Included { read_only: true })
        );
        assert_eq!(alpha.role_of("/r/web"), Some(RepoRole::Primary));
    }

    #[test]
    fn the_primary_is_never_also_included_and_stale_marks_are_ignored() {
        let alpha = project(
            &["/r/web", "/r/api"],
            &[("/r/web", false), ("/r/gone", true)],
        );
        // `/r/web` is the primary by default (the first member).
        assert_eq!(alpha.role_of("/r/web"), Some(RepoRole::Primary));
        assert!(alpha.default_included().is_empty());
    }

    #[test]
    fn a_projet_without_member_has_no_launch_defaults() {
        assert_eq!(project(&[], &[]).launch_defaults(), None);
    }
}
