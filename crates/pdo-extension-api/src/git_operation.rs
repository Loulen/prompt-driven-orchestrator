use serde::{Deserialize, Serialize};

use crate::{Actor, GitAddress, NodeEnv};

/// What a network git operation of the daemon does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum GitOperationKind {
    /// Add a repository by its URL: its full clone, or the check that a clone
    /// already on disk answers to the Actor before it is reused.
    Clone,
    /// Fetch one remote of a repository (New Run, its synchronisation, the
    /// creation of a Run): asked for each of them.
    Fetch,
    /// The shallow clone of a Source de skills, to scan or import it.
    Skills,
    /// The fetch of one remote before a Trigger fires, for its last editor:
    /// asked for each of them.
    TriggerFetch,
    /// The guard of a Trigger, the shell command run before it fires (and its
    /// dry-run): `url` is the path of its target repository (the
    /// `PDO_TARGET_REPO` of the guard), the operation's `guard` names the
    /// execution. The variables reach the guard's shell, never its argv;
    /// [`Extension::guard_ended`](crate::Extension::guard_ended) says when it
    /// is over.
    Guard,
}

/// A network git operation the daemon runs for an Actor, as
/// [`Extension::git_env`](crate::Extension::git_env) sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct GitOperation {
    /// Who the operation is for: the Actor of the gesture, the last editor of
    /// the Trigger for [`GitOperationKind::TriggerFetch`] (the Trigger itself
    /// when no one edited it since the core started recording editors).
    pub actor: Actor,
    /// The Projet the operation is in, if any.
    pub project: Option<String>,
    /// The remote's URL, as git is given it: for a fetch or a push of the
    /// daemon, the one the settings of its machine give for that remote (a
    /// push to a `pushurl` may still go elsewhere: [`GitAddress::reached`]
    /// says where); for a clone, the written one, which git then
    /// rewrites itself. For a [`GitOperationKind::Guard`], the path of the
    /// target repository.
    pub url: String,
    pub kind: GitOperationKind,
    /// The remote's address as written, and as the daemon's machine rewrites
    /// it (contract 1.14): what an extension needs to undo that rewriting
    /// with its variables; without any variable, it applies. `None` for a [`GitOperationKind::Guard`], which
    /// reaches no remote of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<GitAddress>,
    /// The other remotes the same gesture reaches (contract 1.14): those
    /// fetched beside this one, each with an operation of its own, and the
    /// submodules, which git fetches with the variables given here. Never
    /// [`Self::address`]; empty when there is none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub other_addresses: Vec<GitAddress>,
    /// The guard's execution, for a [`GitOperationKind::Guard`] only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guard: Option<GuardRun>,
}

impl GitOperation {
    /// `kind` on `url` for `actor`, in no Projet; `url` is the address as
    /// written until [`Self::at`] says otherwise.
    pub fn new(actor: Actor, url: impl Into<String>, kind: GitOperationKind) -> Self {
        let url = url.into();
        Self {
            actor,
            project: None,
            address: (kind != GitOperationKind::Guard).then(|| GitAddress::new(&url)),
            other_addresses: Vec::new(),
            url,
            kind,
            guard: None,
        }
    }

    /// The same operation, on the remote at `address`.
    pub fn at(mut self, address: GitAddress) -> Self {
        self.address = Some(address);
        self
    }

    /// The same operation, whose gesture also reaches `others`.
    pub fn beside(mut self, others: Vec<GitAddress>) -> Self {
        self.other_addresses = others;
        self
    }

    /// The guard `guard`, run in `target_repo` for `actor`, in no Projet.
    pub fn guard(actor: Actor, target_repo: impl Into<String>, guard: GuardRun) -> Self {
        Self {
            guard: Some(guard),
            ..Self::new(actor, target_repo, GitOperationKind::Guard)
        }
    }

    /// The same operation, in the Projet `project`.
    pub fn in_project(mut self, project: impl Into<String>) -> Self {
        self.project = Some(project.into());
        self
    }
}

/// One execution of a guard: its id, unique to it, which
/// [`GuardEnd`] repeats, and the Trigger it guards (`None` for the dry-run of
/// a guard not saved yet).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub struct GuardRun {
    pub id: String,
    pub trigger_id: Option<String>,
}

impl GuardRun {
    /// The execution `id` of the guard of the Trigger `trigger_id`, if any.
    pub fn new(id: impl Into<String>, trigger_id: Option<String>) -> Self {
        Self {
            id: id.into(),
            trigger_id,
        }
    }
}

/// How a guard ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum GuardOutcome {
    /// It exited 0: the Trigger fires.
    Passed,
    /// It exited non-zero (or a signal killed it): the Trigger skips.
    Skipped,
    /// It could not run (its shell did not start, its process failed).
    Failed,
    /// It ran past its timeout and was killed.
    TimedOut,
}

/// The end of a guard, as
/// [`Extension::guard_ended`](crate::Extension::guard_ended) sees it: the
/// execution, who and where it ran for (as [`GitOperation`] gave them), how it
/// ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct GuardEnd {
    pub guard: GuardRun,
    pub actor: Actor,
    pub project: Option<String>,
    pub outcome: GuardOutcome,
}

impl GuardEnd {
    /// The end of the guard `operation` describes, with `outcome`; `None`
    /// when `operation` is no guard.
    pub fn of(operation: &GitOperation, outcome: GuardOutcome) -> Option<Self> {
        Some(Self {
            guard: operation.guard.clone()?,
            actor: operation.actor.clone(),
            project: operation.project.clone(),
            outcome,
        })
    }
}

/// What an extension gives a network git operation
/// ([`Extension::git_env`](crate::Extension::git_env)): the environment
/// variables git runs with, a short text naming what they provide, which
/// the failure message quotes when the remote refuses them, and the sentence
/// the core ends that message with.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct GitEnv {
    pub env: NodeEnv,
    /// `alice's token for git.example.com`; `None` names nothing more than the
    /// Actor.
    pub label: Option<String>,
    /// The sentence that follows the failure message when the remote refuses
    /// the credentials (API 0.47): `Store a token in your profile.`. Read even
    /// when no variable is given, so it can follow a refusal of the daemon's
    /// own credentials. `None`: the message ends with git's words.
    pub hint: Option<String>,
}

impl GitEnv {
    /// These variables, labelled with nothing.
    pub fn new(env: NodeEnv) -> Self {
        Self {
            env,
            label: None,
            hint: None,
        }
    }

    /// The same variables, named by `label` in a failure message.
    pub fn labelled(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The same answer, its refusal message followed by `hint` (API 0.47).
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Whether it gives no variable (a hint alone is no variable).
    pub fn is_empty(&self) -> bool {
        self.env.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_operation_serializes_what_it_knows() {
        let op = GitOperation::new(
            Actor::LocalOperator,
            "https://git.example.com/acme/app.git",
            GitOperationKind::TriggerFetch,
        )
        .in_project("p1");
        assert_eq!(
            serde_json::to_value(&op).unwrap(),
            serde_json::json!({
                "actor": { "kind": "local_operator" }, "project": "p1",
                "url": "https://git.example.com/acme/app.git", "kind": "trigger_fetch",
                "address": { "written": "https://git.example.com/acme/app.git" },
            })
        );
    }

    #[test]
    fn an_operation_says_the_written_address_and_the_others() {
        let op = GitOperation::new(
            Actor::LocalOperator,
            "https://mirror/app.git",
            GitOperationKind::Fetch,
        )
        .at(GitAddress::new("git@forge:app.git").rewritten_to("https://mirror/app.git"))
        .beside(vec![GitAddress::new("https://other/app.git")]);
        let wire = serde_json::to_value(&op).unwrap();
        assert_eq!(
            wire,
            serde_json::json!({
                "actor": { "kind": "local_operator" }, "project": null,
                "url": "https://mirror/app.git", "kind": "fetch",
                "address": {
                    "written": "git@forge:app.git", "effective": "https://mirror/app.git",
                },
                "other_addresses": [{ "written": "https://other/app.git" }],
            })
        );
        assert_eq!(serde_json::from_value::<GitOperation>(wire).unwrap(), op);
    }

    /// What a PDO of contract 1.13 or before sends.
    #[test]
    fn an_operation_without_addresses_is_read() {
        let op: GitOperation = serde_json::from_value(serde_json::json!({
            "actor": { "kind": "local_operator" }, "project": null,
            "url": "https://forge/app.git", "kind": "fetch",
        }))
        .unwrap();
        assert_eq!((op.address, op.other_addresses), (None, Vec::new()));
    }

    #[test]
    fn a_guard_names_its_execution_and_its_end_repeats_it() {
        let op = GitOperation::guard(
            Actor::LocalOperator,
            "/repos/app",
            GuardRun::new("g1", Some("t1".into())),
        )
        .in_project("p1");
        assert_eq!(
            serde_json::to_value(&op).unwrap(),
            serde_json::json!({
                "actor": { "kind": "local_operator" }, "project": "p1",
                "url": "/repos/app", "kind": "guard",
                "guard": { "id": "g1", "trigger_id": "t1" },
            })
        );
        let end = GuardEnd::of(&op, GuardOutcome::TimedOut).unwrap();
        assert_eq!(
            serde_json::to_value(&end).unwrap(),
            serde_json::json!({
                "guard": { "id": "g1", "trigger_id": "t1" },
                "actor": { "kind": "local_operator" }, "project": "p1",
                "outcome": "timed_out",
            })
        );
        let clone = GitOperation::new(Actor::LocalOperator, "u", GitOperationKind::Clone);
        assert_eq!(GuardEnd::of(&clone, GuardOutcome::Passed), None);
    }

    #[test]
    fn an_env_carries_its_label() {
        let env = GitEnv::new(NodeEnv::from([("GIT_CONFIG_COUNT".into(), "1".into())]))
            .labelled("a token");
        assert!(!env.is_empty());
        assert_eq!(env.label.as_deref(), Some("a token"));
        assert!(GitEnv::default().is_empty());
    }

    #[test]
    fn a_hint_alone_gives_no_variable() {
        let env = GitEnv::default().hint("Store a token in your profile.");
        assert!(env.is_empty());
        assert_eq!(env.hint.as_deref(), Some("Store a token in your profile."));
    }
}
