//! `pdo project member`: attach or detach a repository, set its Rôle de
//! dépôt (CONTEXT.md) or its branche source, over `/projects/{id}/members`.

use anyhow::Result;
use clap::{Subcommand, ValueEnum};
use pdo_platform::adapters::cli::daemon::{
    absolute_path as member_path, print_json, segment, Daemon,
};
use serde_json::json;

use super::clone::{add_by_url, names_a_url};
use super::render::{branch_line, member_done, role_line};

#[derive(Subcommand, Debug)]
pub enum MemberAction {
    /// Attach a repository to the Project, by its path or its URL (a no-op
    /// when it already is a member).
    Add {
        id: String,
        /// A folder on the daemon's machine, or the URL of a repository
        /// (https, ssh, git@host:owner/name, file). A URL is cloned on the
        /// daemon's machine, into a folder of its name in the clones folder
        /// of Settings, with the git credentials the daemon has for you,
        /// never those of your own machine; an existing clone of it is
        /// reused. The command waits for the clone and prints its path.
        /// Ctrl+C cancels the clone: nothing is kept, nothing is added.
        #[arg(value_name = "PATH_OR_URL")]
        repository: String,
        #[arg(long)]
        json: bool,
    },
    /// Detach a repository from the Project.
    Remove {
        id: String,
        path: String,
        #[arg(long)]
        json: bool,
    },
    /// Set the role of a member repository: what a Run launched in the
    /// Project receives when it names no repository (New Run prechecks the
    /// same).
    Role {
        id: String,
        path: String,
        #[arg(value_enum)]
        role: RoleArg,
        #[arg(long)]
        json: bool,
    },
    /// Fix the source branch a Run launched in the Project without a branch
    /// is cut from (its tracking ref first, after a fetch). Without BRANCH,
    /// or with --clear, back to the default branch of the remote
    /// (origin/HEAD).
    Branch {
        id: String,
        path: String,
        branch: Option<String>,
        /// Back to the default branch of the remote.
        #[arg(long, conflicts_with = "branch")]
        clear: bool,
        #[arg(long)]
        json: bool,
    },
}

/// The role of a member repository of a Project.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum RoleArg {
    /// The default primary repository (one; the former one becomes included,
    /// read-write).
    Primary,
    /// Included by default, read-write.
    IncludedReadWrite,
    /// Included by default, read-only.
    IncludedReadOnly,
    /// Offered at launch, unchecked.
    NotIncluded,
}

impl RoleArg {
    /// The role as `PATCH /projects/{id}/members` names it.
    fn wire(self) -> &'static str {
        match self {
            RoleArg::Primary => "primary",
            RoleArg::IncludedReadWrite => "included_read_write",
            RoleArg::IncludedReadOnly => "included_read_only",
            RoleArg::NotIncluded => "not_included",
        }
    }
}

pub(super) fn member(daemon: &Daemon, action: MemberAction) -> Result<()> {
    let (id, path, json, verb) = match action {
        MemberAction::Add {
            id,
            repository,
            json,
        } if names_a_url(&repository) => return add_by_url(daemon, &id, &repository, json),
        MemberAction::Add {
            id,
            repository,
            json,
        } => (id, repository, json, "added"),
        MemberAction::Remove { id, path, json } => (id, path, json, "removed"),
        MemberAction::Role {
            id,
            path,
            role,
            json,
        } => {
            let path = member_path(&path)?;
            let project = daemon
                .patch(
                    &format!("/projects/{}/members", segment(&id)),
                    &json!({ "path": path, "role": role.wire() }),
                )?
                .ok()?
                .json()?;
            if json {
                print_json(&project);
            } else {
                println!("{path}: {}", role_line(&project, &path));
            }
            return Ok(());
        }
        MemberAction::Branch {
            id,
            path,
            branch,
            clear: _,
            json,
        } => {
            let path = member_path(&path)?;
            let project = daemon
                .patch(
                    &format!("/projects/{}/members", segment(&id)),
                    &json!({ "path": path, "source_branch": branch }),
                )?
                .ok()?
                .json()?;
            if json {
                print_json(&project);
            } else {
                println!("{path}: {}", branch_line(&project, &path));
            }
            return Ok(());
        }
    };
    let path = member_path(&path)?;
    let body = json!({ "path": path });
    let answer = if verb == "added" {
        daemon.post(&format!("/projects/{}/members", segment(&id)), Some(&body))?
    } else {
        daemon.delete(&format!("/projects/{}/members", segment(&id)), Some(&body))?
    };
    let project = answer.ok()?.json()?;
    member_done(&project, &path, verb, json);
    Ok(())
}
