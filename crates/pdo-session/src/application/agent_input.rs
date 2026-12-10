//! The **agent's input** of a node (CORE-488): the two gestures the Brouillon
//! of the Mode Chat rides on when the person switches between the thread and
//! the terminal.
//!
//! - **Write the input**: empty the agent's input, then type a text into it,
//!   line breaks included, **without** Enter — the person completes and
//!   submits it in the terminal.
//! - **Take the input**: read on screen what the agent's input holds, then
//!   empty it — the text goes back to the Brouillon.
//!
//! Both type as a person would, through the **Profil de saisie** of the
//! node's harness: without one, writing and reading are refused as not
//! supported and nothing is typed. Authorized as the « send text into a
//! node's terminal » gesture (`node` × `send_text`). Never into a terminal
//! another poste drives: what PDO types would mix with what that person types.

use std::sync::Arc;
use std::time::Duration;

use pdo_harness::probes::Keystroke;
use pdo_harness::registry::{InputProfile, TYPING_PACE_MS};
use pdo_kernel::authorization::{authorize, Denied};
use pdo_kernel::extension_host::ExtensionHost;
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use std::collections::HashMap;

use tokio::sync::{Mutex, OwnedMutexGuard};
use tracing::info;

use crate::application::declared_wait::{node_target, TypedInput};
use crate::application::ports::{
    NoInputProfiles, NoRunProjects, NodeInputs, NodeWaits, RunProjects, Tmux,
};
use crate::application::shared_terminal::{Pilot, SharedTerminalRegistry};
use crate::application::terminal_text::{live_node_session, TERMINAL_TEXT_MAX_BYTES};
use crate::domain::declared_wait::WaitRefusal;

/// The pause between two keystrokes PDO types into an agent's input.
pub const TYPING_PACE: Duration = Duration::from_millis(TYPING_PACE_MS);

/// `POST /runs/{run_id}/nodes/{node_id}/input`.
pub struct WriteInputCommand {
    pub run_id: String,
    pub node_id: String,
    /// The node's current iteration when absent.
    pub iter: Option<i64>,
    /// The text; empty only empties the input.
    pub text: String,
    /// The poste (browser) it comes from, `None` for a request from no poste.
    pub poste: Option<String>,
}

/// `POST /runs/{run_id}/nodes/{node_id}/input/take`.
pub struct TakeInputCommand {
    pub run_id: String,
    pub node_id: String,
    pub iter: Option<i64>,
    pub poste: Option<String>,
}

/// What the agent's input held, now empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputTaken {
    pub iter: i64,
    pub text: String,
}

/// Why nothing was typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputError {
    Refused(Denied),
    /// The node holds no session whose input could be reached.
    Session(WaitRefusal, i64),
    /// Over [`TERMINAL_TEXT_MAX_BYTES`].
    TooLong,
    /// Another poste drives the terminal.
    NotPilot(Pilot),
    /// The node's harness declares no Profil de saisie.
    NoProfile,
    /// The screen shows no input box (a dialog, the harness starting).
    Unreadable,
    /// tmux refused a keystroke into this session (some may be typed).
    Failed(String),
}

impl InputError {
    /// The stable reason the routes name.
    pub fn slug(&self) -> &'static str {
        match self {
            Self::Refused(_) => "refused",
            Self::Session(wait, _) => wait.slug(),
            Self::TooLong => "text_too_long",
            Self::NotPilot(_) => "not_pilot",
            Self::NoProfile => "input_not_supported",
            Self::Unreadable => "input_unreadable",
            Self::Failed(_) => "keys_failed",
        }
    }
}

pub struct AgentInput {
    waits: Arc<dyn NodeWaits>,
    tmux: Arc<dyn Tmux>,
    inputs: Arc<dyn NodeInputs>,
    typed: Arc<TypedInput>,
    host: Arc<dyn ExtensionHost>,
    projects: Arc<dyn RunProjects>,
    terminals: Arc<SharedTerminalRegistry>,
    pace: Duration,
    /// The sessions being typed into, shared with the Réponse: two texts' keys
    /// never mix in one session.
    typing: Arc<TypingLocks>,
}

/// One lock per session PDO types into: a Réponse and a write of the input,
/// from two postes, never interleave their keystrokes.
#[derive(Default)]
pub struct TypingLocks(std::sync::Mutex<HashMap<String, Arc<Mutex<()>>>>);

impl TypingLocks {
    /// Hold `session` until the guard drops.
    pub async fn lock(&self, session: &str) -> OwnedMutexGuard<()> {
        let lock = {
            let mut locks = self.0.lock().unwrap_or_else(|e| e.into_inner());
            // Forget the sessions nobody types into any more.
            locks.retain(|_, l| Arc::strong_count(l) > 1);
            locks.entry(session.to_string()).or_default().clone()
        };
        lock.lock_owned().await
    }
}

impl AgentInput {
    pub fn new(
        waits: Arc<dyn NodeWaits>,
        tmux: Arc<dyn Tmux>,
        typed: Arc<TypedInput>,
        host: Arc<dyn ExtensionHost>,
    ) -> Self {
        Self {
            waits,
            tmux,
            inputs: Arc::new(NoInputProfiles),
            typed,
            host,
            projects: Arc::new(NoRunProjects),
            terminals: Arc::default(),
            pace: TYPING_PACE,
            typing: Arc::default(),
        }
    }

    /// The same use case, the harnesses' profiles read in `inputs`.
    pub fn with_inputs(mut self, inputs: Arc<dyn NodeInputs>) -> Self {
        self.inputs = inputs;
        self
    }

    /// The same use case, reading who drives each terminal in `terminals`.
    pub fn with_terminals(mut self, terminals: Arc<SharedTerminalRegistry>) -> Self {
        self.terminals = terminals;
        self
    }

    /// The same use case, its Operations in the Projets `projects` gives.
    pub fn with_projects(mut self, projects: Arc<dyn RunProjects>) -> Self {
        self.projects = projects;
        self
    }

    /// The same use case, typing under the per-session locks `typing`.
    pub fn with_typing(mut self, typing: Arc<TypingLocks>) -> Self {
        self.typing = typing;
        self
    }

    /// The same use case, pausing `pace` between two keystrokes (tests: zero).
    pub fn with_pace(mut self, pace: Duration) -> Self {
        self.pace = pace;
        self
    }

    /// Empty the agent's input of `(run, node, iter)`, then type `text` into
    /// it, no Enter. Returns the iteration whose session received it.
    pub async fn write(
        &self,
        actor: &Actor,
        command: WriteInputCommand,
    ) -> Result<i64, InputError> {
        self.authorize(actor, &command.run_id, &command.node_id)
            .await?;
        if command.text.len() > TERMINAL_TEXT_MAX_BYTES {
            return Err(InputError::TooLong);
        }
        let (iter, session, profile) = self
            .reach(
                &command.run_id,
                &command.node_id,
                command.iter,
                command.poste.as_deref(),
            )
            .await?;
        let _typing = self.typing.lock(&session).await;
        let held = self
            .tmux
            .capture(&session)
            .and_then(|screen| profile.read(&screen))
            .ok_or(InputError::Unreadable)?;
        let mut keys = profile.clear_keys(held.lines);
        keys.extend(profile.type_keys(&command.text));
        if !press(self.tmux.as_ref(), &session, &keys, self.pace).await {
            return Err(InputError::Failed(session));
        }
        if !command.text.trim().is_empty() {
            self.typed.mark(&session);
        }
        info!(
            "Run {}: typed {} bytes into the input of {} iter-{iter}",
            command.run_id,
            command.text.len(),
            command.node_id
        );
        Ok(iter)
    }

    /// Read what the agent's input of `(run, node, iter)` holds, then empty
    /// it.
    pub async fn take(
        &self,
        actor: &Actor,
        command: TakeInputCommand,
    ) -> Result<InputTaken, InputError> {
        self.authorize(actor, &command.run_id, &command.node_id)
            .await?;
        let (iter, session, profile) = self
            .reach(
                &command.run_id,
                &command.node_id,
                command.iter,
                command.poste.as_deref(),
            )
            .await?;
        let _typing = self.typing.lock(&session).await;
        let held = self
            .tmux
            .capture(&session)
            .and_then(|screen| profile.read(&screen))
            .ok_or(InputError::Unreadable)?;
        if !held.text.is_empty()
            && !press(
                self.tmux.as_ref(),
                &session,
                &profile.clear_keys(held.lines),
                self.pace,
            )
            .await
        {
            return Err(InputError::Failed(session));
        }
        info!(
            "Run {}: took {} bytes out of the input of {} iter-{iter}",
            command.run_id,
            held.text.len(),
            command.node_id
        );
        Ok(InputTaken {
            iter,
            text: held.text,
        })
    }

    async fn authorize(
        &self,
        actor: &Actor,
        run_id: &str,
        node_id: &str,
    ) -> Result<(), InputError> {
        let operation = Operation::new(ResourceKind::Node, Verb::Action("send_text".into()))
            .on(node_target(run_id, node_id))
            .in_projects(self.projects.projects_of_run(run_id).await);
        authorize(self.host.as_ref(), actor, &operation).map_err(InputError::Refused)
    }

    /// The live session of `(run, node, iter)`, no other poste driving it,
    /// and the profile of its harness.
    async fn reach(
        &self,
        run_id: &str,
        node_id: &str,
        iter: Option<i64>,
        poste: Option<&str>,
    ) -> Result<(i64, String, InputProfile), InputError> {
        let (iter, session) = live_node_session(
            self.waits.as_ref(),
            self.tmux.as_ref(),
            run_id,
            node_id,
            iter,
        )
        .await
        .map_err(|(refusal, iter)| InputError::Session(refusal, iter))?;
        if let Some(pilot) = self.terminals.driver_elsewhere(&session, poste) {
            return Err(InputError::NotPilot(pilot));
        }
        let profile = self
            .inputs
            .input_profile(run_id, node_id)
            .await
            .ok_or(InputError::NoProfile)?;
        Ok((iter, session, profile))
    }
}

/// Press `keys` into `session`, `pace` apart. `false` at the first keystroke
/// tmux refused.
pub(crate) async fn press(
    tmux: &dyn Tmux,
    session: &str,
    keys: &[Keystroke],
    pace: Duration,
) -> bool {
    for (i, key) in keys.iter().enumerate() {
        if i > 0 && !pace.is_zero() {
            tokio::time::sleep(pace).await;
        }
        if !tmux.send_keystroke(session, key) {
            return false;
        }
    }
    true
}
