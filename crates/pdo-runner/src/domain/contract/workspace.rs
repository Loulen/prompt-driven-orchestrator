//! The bodies of the requests on a Run's workspace on the Runner, as they
//! travel ([`super::wire`]): its clone, a node's delivery, a sub-worktree's
//! state, the conversation a resume would re-enter.

use std::path::PathBuf;

use pdo_workspace::domain::commit_identity::CommitIdentity;
use pdo_workspace::domain::worktree_layout::DeliveryNames;
use serde::{Deserialize, Serialize};

use super::AttemptKey;

/// Everything a Runner needs to clone a Run's workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrepareRun {
    pub run_id: String,
    /// Where the Run's branch was pushed, and where it is pushed again after
    /// each node, as its repository writes it: no git setting of the daemon's
    /// machine is applied, the Runner's own are. `None` for a Run without a repository (revision 12): the
    /// Runner clones nothing and makes its folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clone_url: Option<String>,
    /// The Run's branch (`pdo/run-<id>`).
    pub branch: String,
    /// The commit the Run forked from.
    #[serde(default)]
    pub fork_sha: Option<String>,
    /// The environment of the network git operations (credentials).
    #[serde(default)]
    pub git_env: Vec<(String, String)>,
    /// Who signs the commits the Runner makes.
    #[serde(default)]
    pub identity: CommitIdentity,
    /// On a relaunch after the Run's Runner was lost: the last commit pushed
    /// on the Run's branch, the daemon's mirror reset to it. A clone the
    /// Runner kept is reset to it too, dropping what was never pushed; a
    /// fresh clone is already there. `None` at the Run's creation.
    #[serde(default)]
    pub reset_to: Option<String>,
    /// For a Run without a repository that never left this Runner: the
    /// folder it has there keeps its files. Otherwise its folder is made
    /// empty, whatever an earlier stay left.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_folder: bool,
}

/// The Runner's answer to [`PrepareRun`]: where it put the Run. Every path
/// of the Run on the Runner is this root joined with the path relative to
/// the daemon's repository, or, for a Run without one, to its run dir.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunPrepared {
    pub workspace_root: PathBuf,
    /// How long the preparation took on the Runner, in milliseconds; absent
    /// from a Runner that does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub took_ms: Option<u64>,
    /// What the clone did with the Dépôt de référence of the Run's `origin`
    /// (`created`, `fetched`, `recreated`); absent when the Runner keeps
    /// none, or cloned nothing (a clone it already held).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    /// A Run without a repository found its folder there with its files
    /// ([`PrepareRun::keep_folder`]); `false`: it starts empty.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kept_folder: bool,
}

impl RunPrepared {
    /// How the preparation went, as the daemon's log says it after « cloned
    /// under … »: ` in 1.20 s, its reference repository fetched`; nothing
    /// from a Runner that does not say.
    pub fn how(&self) -> String {
        let mut how = String::new();
        if let Some(ms) = self.took_ms {
            how.push_str(&format!(" in {:.2} s", ms as f64 / 1000.0));
        }
        if let Some(reference) = &self.reference {
            how.push_str(&format!(", its reference repository {reference}"));
        }
        how
    }
}

/// A delivery, as it travels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireDeliver {
    pub key: AttemptKey,
    pub run_worktree: PathBuf,
    pub node_worktree: PathBuf,
    pub isolated: bool,
    pub sub_branch: String,
    #[serde(default)]
    pub spawn_base: Option<String>,
    #[serde(default)]
    pub identity: CommitIdentity,
    /// The harness's conversation, to ship its transcript with the Fin de
    /// nœud.
    #[serde(default)]
    pub session_id: Option<String>,
    /// The harness of that conversation (absent: `claude`), whose folder
    /// the transcript is shipped from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness: Option<String>,
    /// The Run's and Node's names the delivery commit is written under
    /// (absent: an older daemon, the legacy `<node-id> iter-<N>` subject).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub names: Option<DeliveryNames>,
}

/// What the conversation of a Tentative is looked up by, where its session
/// ran: its harness, its working directory, the `projects/` root its launch
/// named (`None`: the Runner's own) and its pinned conversation id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationQuery {
    pub run_id: String,
    pub harness: String,
    pub working_dir: PathBuf,
    #[serde(default)]
    pub claude_root: Option<PathBuf>,
    #[serde(default)]
    pub session_id: Option<String>,
}

/// What `ensure_sub_worktree` settled on, as it travels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireEnsured {
    pub entry_state: WireSubWorktreeState,
    pub created: bool,
    #[serde(default)]
    pub base_sha: Option<String>,
}

/// A sub-worktree's state, as it travels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum WireSubWorktreeState {
    Absent,
    Reusable {
        has_work: bool,
        base_moved: bool,
        #[serde(default)]
        interrupted_git_ops: Vec<String>,
    },
    Recyclable {
        detail: String,
    },
    Occupied {
        detail: String,
    },
}

/// The skills a seed delivers into one worktree (ADR-0062 on a provided
/// Runner): the worktree, relative to the root like the files, and the
/// paths it receives, relative to it (`.agents/skills/<name>`,
/// `.claude/skills/<name>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeededSkills {
    pub worktree: String,
    pub paths: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deliver(names: Option<DeliveryNames>) -> WireDeliver {
        WireDeliver {
            key: AttemptKey::new("r", "n", 1, 1),
            run_worktree: "/w".into(),
            node_worktree: "/w".into(),
            isolated: false,
            sub_branch: String::new(),
            spawn_base: None,
            identity: CommitIdentity::default(),
            session_id: None,
            harness: None,
            names,
        }
    }

    #[test]
    fn a_delivery_from_an_older_daemon_carries_no_names() {
        let mut json = serde_json::to_value(deliver(None)).unwrap();
        assert!(json.get("names").is_none(), "no names, no field: {json}");
        json.as_object_mut().unwrap().remove("names");
        let back: WireDeliver = serde_json::from_value(json).unwrap();
        assert_eq!(back.names, None);
    }

    #[test]
    fn the_names_travel_with_the_delivery() {
        let names = DeliveryNames {
            run: "R".into(),
            node: Some("Writer".into()),
        };
        let json = serde_json::to_value(deliver(Some(names.clone()))).unwrap();
        let back: WireDeliver = serde_json::from_value(json).unwrap();
        assert_eq!(back.names, Some(names));
    }
}
