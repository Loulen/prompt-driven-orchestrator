//! What the registry drives a provided Runner by, how it reaches one, and
//! what a Run's provided Runner knows of it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use pdo_extension_api::{AssignmentRequest, RunnerId};
use pdo_session::application::ports::{RemoteTerminal, Tmux};

use super::FormerRunner;
use crate::application::relay::RunOwner;
use crate::application::{BoxFuture, ProvidedDisk, Runner, RunnerPurge};
use crate::domain::contract::{ConversationQuery, DeclaredSession, RunPrepared, Sequenced};
use crate::domain::resume_point::AsideQuery;

/// Why a provided Runner cannot host a Run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CannotHost {
    /// A clause that ends « Runner X cannot host this Run: … ».
    pub why: String,
    /// It speaks too old a revision: another Runner may take the Run, and
    /// this one once updated.
    pub too_old: bool,
}

impl CannotHost {
    /// No Runner can: what the Run is made of stops it.
    pub fn never(why: String) -> Self {
        Self {
            why,
            too_old: false,
        }
    }

    /// This Runner is too old for it.
    pub fn too_old(why: String) -> Self {
        Self { why, too_old: true }
    }
}

/// A Runner an extension provides, as the registry drives it: the [`Runner`]
/// port, plus what only a Runner outside the daemon has — a cloned workspace
/// per Run, agent calls relayed, terminals across the link.
pub trait ProvidedRunner: Runner {
    /// How its provider names it.
    fn id(&self) -> &RunnerId;

    /// Whether the Run of `request` can run there, `root` its root on the
    /// daemon: the branch of its repository must be pushable; without one,
    /// the Runner must speak revision 12 (its link is opened to know it).
    fn can_host(&self, request: &AssignmentRequest, root: &Path) -> Result<(), CannotHost>;

    /// Take a Run on: its git operations are made for `owner`. Before any of
    /// its workspace is made.
    fn adopt(&self, run_id: &str, owner: RunOwner);

    /// The Run's Affectation to it was forgotten (its creation failed): drop
    /// what the daemon knew of the Run there.
    fn drop_affectation(&self, run_id: &str);

    /// The creation of the Run failed after its branch was pushed for the
    /// Runner (from the daemon's repository `daemon_root`): delete that
    /// branch from the remote, since no Run carries it. Nothing when it was
    /// never pushed; a failure is a warning.
    fn unpush_run(&self, run_id: &str, daemon_root: &Path);

    /// The Run is already cloned there under `workspace_root` (a daemon
    /// restart reading its `RunAssigned`): its git operations are made for
    /// `owner`, as at its `adopt`. What `owner` leaves unsaid stays as it is.
    fn restore(&self, run_id: &str, daemon_root: &Path, workspace_root: &Path, owner: RunOwner);

    /// Where the Run is cloned, once it is.
    fn workspace_root(&self, run_id: &str) -> Option<PathBuf>;

    /// How the Run's last clone there went (its duration, what it did with
    /// the Dépôt de référence), once the daemon saw it.
    fn prepared(&self, run_id: &str) -> Option<RunPrepared>;

    /// Apply a completion the Runner relayed (an agent's `pdo complete`):
    /// its outputs written into the mirror, its call answered by the daemon's
    /// API, the answer relayed back. The HTTP status of the answer.
    fn apply_completion(&self, event: &Sequenced) -> BoxFuture<'_, Option<u16>>;

    /// Answer a completion already applied, to an agent still waiting.
    fn answer_duplicate(&self, event: &Sequenced);

    /// The session operations of its sessions, as the session context
    /// drives tmux.
    fn tmux(&self) -> Arc<dyn Tmux>;

    /// The terminal of one of its sessions.
    fn open_terminal(&self, session: &str, cols: u16, rows: u16) -> Option<RemoteTerminal>;

    /// One connection to `port` on its loopback, over its link (revision
    /// 7): refused when it is not linked, too old, or nothing listens there.
    fn open_port(
        &self,
        port: u16,
    ) -> BoxFuture<'_, Result<super::PortConnection, super::PortRefused>>;

    /// Its provider declared it lost: no more commands go to it.
    fn mark_lost(&self, detail: &str);

    /// Open its link if none is open: the sessions it declares there reach
    /// the decision side ([`Declaration`]). `Err` when it cannot be reached.
    fn reach(&self) -> anyhow::Result<()>;

    /// Whether its provider declared it lost.
    /// Stop a session this Runner declared only if it still runs the
    /// declared Tentative: a Tentative launched since under the same name is
    /// never stopped (CORE-502). Whether it was stopped.
    fn stop_declared(&self, session: &DeclaredSession) -> bool;
    fn is_lost(&self) -> bool;

    /// Take a Run over whose Runner was lost: clone it from its pushed
    /// branch (the daemon's mirror was reset to it), and its secondary
    /// repositories (`(repository, snapshot, sha)`, daemon paths). `stayed`:
    /// it is the Runner the Run was on last, so a Run without a repository
    /// finds the files of its folder there again; it starts from an empty
    /// folder anywhere else ([`RunPrepared::kept_folder`]).
    fn take_over(
        &self,
        run_id: &str,
        daemon_root: &Path,
        secondaries: &[(PathBuf, PathBuf, String)],
        stayed: bool,
    ) -> anyhow::Result<()>;

    /// Purge the *Caches de build* of a Run's cloned workspace there. Never
    /// fails: a purge the Runner cannot do (protocol 2, lost, unreachable, a
    /// failure there) is [`RunnerPurge::not_done`] with its reason.
    fn purge_caches(&self, run_id: &str) -> RunnerPurge;

    /// What the Run's clone there holds that its remote does not
    /// (uncommitted files, commits never pushed; `pushed`, the commits the
    /// daemon knows were pushed), for the **Travail retenu** of an archive.
    /// `Err` names why the Runner could not tell (lost, unreachable, silent
    /// past a probe's timeout, a peer below revision 9): never read as clean.
    fn clone_state(
        &self,
        _run_id: &str,
        _pushed: &[String],
    ) -> Result<crate::domain::contract::CloneState, String> {
        Err(format!(
            "the Runner `{}` does not tell the state of its clone",
            self.id().as_str()
        ))
    }

    /// The last *Santé du disque* it reported with its heartbeat.
    fn disk(&self) -> ProvidedDisk;

    /// The versions of its harnesses it last declared (revision 10), kept
    /// once it is lost; `None` while it declares none.
    fn harness_versions(&self) -> Option<crate::domain::contract::HarnessVersions> {
        None
    }

    /// Where the Runner keeps the conversation `query` names (its paths the
    /// daemon's, translated on the way): its path there, `None` when none is
    /// written there; `Err` when the Runner could not be asked.
    fn conversation(&self, query: &ConversationQuery) -> anyhow::Result<Option<PathBuf>>;

    /// Take a Run that waited for a place (API 0.46): its branch, cut in the
    /// daemon's mirror at its creation, pushed, then cloned there as
    /// [`take_over`](Self::take_over) clones it. A failure after the push
    /// leaves the branch for [`unpush_run`](Self::unpush_run).
    fn take_waiting(
        &self,
        run_id: &str,
        daemon_root: &Path,
        secondaries: &[(PathBuf, PathBuf, String)],
    ) -> anyhow::Result<()>;

    /// Reset the mirror of a Run (under the daemon's repository
    /// `daemon_root`) to the last commit the Runner pushed. The commit, `None`
    /// when nothing was pushed, or why it could not.
    fn reset_mirror(&self, run_id: &str, daemon_root: &Path) -> anyhow::Result<Option<String>>;

    /// Commit the work in progress of `working_dir` (the daemon's path) on
    /// the Runner and push it as the hidden ref `git_ref` (ADR-0133), and
    /// mirror the annex conversations of `conversation` (the node's): the
    /// commit, `None` when the Runner keeps no Point de reprise.
    fn push_resume_point(
        &self,
        _run_id: &str,
        _working_dir: &Path,
        _git_ref: &str,
        _message: &str,
        _conversation: Option<&ConversationQuery>,
    ) -> anyhow::Result<Option<String>> {
        Ok(None)
    }

    /// Restore into `working_dir` (the daemon's path) the newest of the
    /// hidden refs `refs` that carries its HEAD: the commit restored.
    fn restore_resume_point(
        &self,
        _run_id: &str,
        _working_dir: &Path,
        _refs: &[String],
    ) -> anyhow::Result<Option<String>> {
        Ok(None)
    }

    /// Restore into `working_dir`, a path of the daemon's own (the Run went
    /// back to the embedded Runner after it left this one, `former`), the
    /// newest of the hidden refs `refs` that carries its HEAD, fetched with the
    /// Run's credentials on this Runner: the commit restored, `None` when none
    /// applies or the Runner keeps no Point de reprise.
    fn restore_resume_point_on_daemon(
        &self,
        _run_id: &str,
        _working_dir: &Path,
        _refs: &[String],
        _former: &FormerRunner,
    ) -> anyhow::Result<Option<String>> {
        Ok(None)
    }

    /// Send the conversation `query` names (its paths the daemon's) the
    /// daemon's mirror holds to where the Runner reads it: `false` when there
    /// is none to send, or the Runner takes none.
    fn send_conversation(&self, _query: &ConversationQuery) -> anyhow::Result<bool> {
        Ok(false)
    }

    /// Delete the hidden refs of the Run from its remote, from the daemon's
    /// repository `former` names, for the owner it names: how many there were.
    fn delete_resume_points(&self, _run_id: &str, _former: &FormerRunner) -> anyhow::Result<usize> {
        Ok(0)
    }

    /// What the Points de reprise of the Run hold that no branch does, read
    /// from the daemon's repository `former` names, for the owner it names, for
    /// the **Travail retenu** of an archive. `Err` says why its remote could
    /// not be read: never clean.
    fn work_set_aside(
        &self,
        _run_id: &str,
        _query: &AsideQuery,
        _former: &FormerRunner,
    ) -> Result<crate::domain::contract::CloneState, String> {
        Err(format!(
            "the Runner `{}` keeps no Point de reprise",
            self.id().as_str()
        ))
    }

    /// Tell the Runner it is drained (ADR-0133): one that drains on its stop
    /// signal stops. Nothing on a link that does not carry it.
    fn tell_drained(&self) {}

    /// The Instance of the Runner's process (ADR-0133): what its link's
    /// Welcome said, the link opened when none is. `None` when the Runner
    /// cannot be reached, or says none.
    fn instance(&self) -> Option<String> {
        None
    }

    /// The Instance its open link said, without opening one: `None` without
    /// a link.
    fn linked_instance(&self) -> Option<String> {
        None
    }

    /// Tell the Runner the Runs the daemon entrusts to it (ADR-0136), on its
    /// open link only: it tidies every other one. Nothing without a link, on
    /// a link that does not carry it (revision 6), or once it is lost.
    fn tell_entrusted(&self, _runs: &[crate::domain::end_of_run::EntrustedRun]) {}
}

/// The node sessions a provided Runner declared alive at the opening of a
/// link (CORE-502), handed to the decision side: it reattaches the current
/// Tentative of a node its loss interrupted and stops the others, on the
/// Runner that declared them. From revision 6 it is handed at every opening,
/// sessions or not: the decision side then tells the Runner the Runs it
/// entrusts to it (ADR-0136).
pub struct Declaration {
    pub runner: RunnerId,
    pub sessions: Vec<DeclaredSession>,
    /// The Runner that declared them, where a session is stopped: the one the
    /// registry holds, or the one it is about to hold once its link opened.
    pub on: Arc<dyn ProvidedRunner>,
}

/// Why a provided Runner did not take a Run at its creation (its clone
/// failed there, the link refused it): the Runner's answer, not a failure of
/// the daemon. The context of the error, whose chain carries the cause.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnerRefusedRun {
    /// How people read the Runner.
    pub runner: String,
}

impl std::fmt::Display for RunnerRefusedRun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the Runner `{}` could not take the Run", self.runner)
    }
}

/// Whether `error` is a provided Runner's refusal of a Run.
pub fn refused_by_runner(error: &anyhow::Error) -> bool {
    error.downcast_ref::<RunnerRefusedRun>().is_some()
}

/// How the registry reaches a provided Runner it was told the name of.
pub trait RunnerConnector: Send + Sync {
    fn connect(&self, id: &RunnerId) -> Arc<dyn ProvidedRunner>;
}

/// What a Run's provided Runner knows of it.
impl super::RunnerRegistry {
    /// Where a Run is cloned on its provided Runner.
    pub fn workspace_root(&self, run_id: &str) -> Option<PathBuf> {
        self.provided_for(run_id)?.workspace_root(run_id)
    }

    /// How a Run's last clone on its provided Runner went.
    pub fn prepared(&self, run_id: &str) -> Option<RunPrepared> {
        self.provided_for(run_id)?.prepared(run_id)
    }

    /// What the clone of a Run on its provided Runner holds that its remote
    /// does not ([`ProvidedRunner::clone_state`]): `None` for a Run on the
    /// embedded Runner, which has no clone; else the Runner's id and its
    /// answer. Blocking: the Runner's answer.
    pub fn clone_state(
        &self,
        run_id: &str,
        pushed: &[String],
    ) -> Option<(String, Result<crate::domain::contract::CloneState, String>)> {
        let provided = self.provided_for(run_id)?;
        Some((
            provided.id().to_string(),
            provided.clone_state(run_id, pushed),
        ))
    }

    /// Where the provided Runner of the Run `query` names keeps that
    /// conversation (CORE-401): `None` when the Run is on the embedded
    /// Runner, whose conversations are on the daemon's disk; else the
    /// Runner's answer ([`ProvidedRunner::conversation`]).
    pub fn conversation_on_runner(
        &self,
        query: &ConversationQuery,
    ) -> Option<anyhow::Result<Option<PathBuf>>> {
        Some(self.provided_for(&query.run_id)?.conversation(query))
    }
}
