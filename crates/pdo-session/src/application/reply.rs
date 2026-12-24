//! The **Réponse** (CONTEXT.md, CORE-365): a message an Actor writes in a
//! node's panel, that the daemon **types and submits** into the agent's
//! session, as is — no runtime prefix: the turn is the user's, and the
//! Steering counter counts it as a Message de pilotage.
//!
//! Typed, not pasted (CORE-488, ADR draft « la Réponse est tapée dans la
//! saisie de l'agent »): a harness wraps a paste in tags of its own
//! (`<pasted_content>` on Claude Code), and the agent reads it as a content of
//! uncertain origin. Through the **Profil de saisie** of the node's harness,
//! the daemon empties the agent's input, types the text, line breaks with the
//! harness's newline key, then presses Enter: the agent receives exactly the
//! text. A harness without a profile still gets a bracketed paste.
//!
//! The sibling of [`crate::application::write_to_node::WriteToNode`] — the same
//! keystrokes, other guards:
//! - any moment of a live session, not only a wait: during the agent's turn
//!   the message is queued as a typed one would be;
//! - open to a **spectator** of the shared terminal, and it takes **no**
//!   control: no `NodeTakenOver`, the pilot stays who it was;
//! - when the node waits for a person, the Réponse lifts that wait as the
//!   keystroke it replaces does (`NodeResumed`, source [`SOURCE`]).
//!
//! Authorized as the « send text into a node's terminal » gesture
//! (`node` × `send_text`). Refused by name: a `script` node, a node with no
//! live session (ended, an older iteration, never started), a blank or
//! oversized text. A node whose Run was set aside (ADR-0133) holds no
//! session: its Réponse is kept, and asks for the Reprise of its Run.
//!
//! Refused while a dialog of the harness holds the screen (CORE-630): its
//! Enter would pick the dialog's default option, unseen from a panel or a
//! page. Told by the Profil de saisie's read of the screen: no input box, and
//! no native question open in the transcript (pasted over, as before).

use std::sync::Arc;

use pdo_kernel::authorization::{authorize, Denied};
use pdo_kernel::extension_host::ExtensionHost;
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use tokio::sync::Mutex;
use tracing::{info, warn};

use crate::application::agent_input::{press, TypingLocks, TYPING_PACE};
use crate::application::declared_wait::{node_target, TypedInput};
use crate::application::ports::{
    NoInputProfiles, NoQuestions, NoRunProjects, NodeInputs, NodeQuestions, NodeWaits,
    QuestionLookup, RunProjects, Tmux,
};
use crate::application::shared_terminal::SharedTerminalRegistry;
use crate::application::terminal_text::live_node_session;
use crate::domain::declared_wait::{liftable, WaitRefusal};
use crate::domain::set_aside::SetAsideResume;

/// The longest Réponse: a few paragraphs, never a document — the same cap as
/// « Copy & send to terminal ».
pub const REPLY_MAX_BYTES: usize = crate::application::terminal_text::TERMINAL_TEXT_MAX_BYTES;

/// Where a resumption comes from when a Réponse lifted the wait
/// (`NodeResumed.source`).
pub const SOURCE: &str = "reply";

/// `POST /runs/{run_id}/nodes/{node_id}/reply`.
pub struct ReplyCommand {
    pub run_id: String,
    pub node_id: String,
    /// The iteration whose session receives the Réponse; the node's current
    /// one when absent.
    pub iter: Option<i64>,
    pub text: String,
    /// The poste (browser) it comes from, `None` for a request from no poste
    /// (the CLI): only tells whether someone else has the terminal.
    pub poste: Option<String>,
}

/// A Réponse delivered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replied {
    /// The iteration whose session received it.
    pub iter: i64,
    /// It lifted the wait the node showed.
    pub resumed: bool,
    /// Another poste has the hand on the terminal, and keeps it.
    pub pilot_elsewhere: bool,
    /// The node waited set aside (ADR-0133): no session received it, it is
    /// kept and asked for the Reprise of its Run.
    pub set_aside: Option<SetAsideResume>,
}

/// Why nothing was sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplyError {
    Refused(Denied),
    /// The node holds no session that could receive it: why, and the
    /// iteration asked about.
    Session(WaitRefusal, i64),
    /// Blank text.
    Empty,
    /// Over [`REPLY_MAX_BYTES`].
    TooLong,
    /// tmux refused the text (or the Enter) into this session.
    Failed(String),
    /// The node waits set aside, and its Run could not be read to keep the
    /// Réponse: why.
    NotKept(String),
    /// A dialog of the harness holds the screen in place of its input box
    /// (CORE-630): answer it in the terminal, then send again.
    HarnessDialog,
}

pub struct Reply {
    waits: Arc<dyn NodeWaits>,
    tmux: Arc<dyn Tmux>,
    typed: Arc<TypedInput>,
    host: Arc<dyn ExtensionHost>,
    projects: Arc<dyn RunProjects>,
    terminals: Arc<SharedTerminalRegistry>,
    inputs: Arc<dyn NodeInputs>,
    questions: Arc<dyn NodeQuestions>,
    pace: std::time::Duration,
    /// The sessions being typed into, shared with the agent's input gestures.
    typing: Arc<TypingLocks>,
    /// One Réponse at a time: of two answers to the same wait, the second
    /// finds the node running and lifts nothing.
    one_at_a_time: Mutex<()>,
}

impl Reply {
    pub fn new(
        waits: Arc<dyn NodeWaits>,
        tmux: Arc<dyn Tmux>,
        typed: Arc<TypedInput>,
        host: Arc<dyn ExtensionHost>,
    ) -> Self {
        Self {
            waits,
            tmux,
            typed,
            host,
            projects: Arc::new(NoRunProjects),
            terminals: Arc::default(),
            inputs: Arc::new(NoInputProfiles),
            questions: Arc::new(NoQuestions),
            pace: TYPING_PACE,
            typing: Arc::default(),
            one_at_a_time: Mutex::new(()),
        }
    }

    /// The same use case, the harnesses' Profils de saisie read in `inputs`.
    pub fn with_inputs(mut self, inputs: Arc<dyn NodeInputs>) -> Self {
        self.inputs = inputs;
        self
    }

    /// The same use case, telling a native question on screen from a dialog
    /// of the harness by the transcripts `questions` reads.
    pub fn with_questions(mut self, questions: Arc<dyn NodeQuestions>) -> Self {
        self.questions = questions;
        self
    }

    /// The same use case, typing under the per-session locks `typing` (shared
    /// with the agent's input gestures: two texts' keys never mix).
    pub fn with_typing(mut self, typing: Arc<TypingLocks>) -> Self {
        self.typing = typing;
        self
    }

    /// The same use case, pausing `pace` between two keystrokes (tests: zero).
    pub fn with_pace(mut self, pace: std::time::Duration) -> Self {
        self.pace = pace;
        self
    }

    /// The same use case, reading who has the hand on each terminal in
    /// `terminals`.
    pub fn with_terminals(mut self, terminals: Arc<SharedTerminalRegistry>) -> Self {
        self.terminals = terminals;
        self
    }

    /// The same use case, its Operations in the Projets `projects` gives.
    pub fn with_projects(mut self, projects: Arc<dyn RunProjects>) -> Self {
        self.projects = projects;
        self
    }

    /// Type `text` into the session of `(run, node, iter)` and submit it, on
    /// behalf of `actor`; lift the node's wait if it shows one a person's
    /// answer lifts.
    pub async fn execute(
        &self,
        actor: &Actor,
        command: ReplyCommand,
    ) -> Result<Replied, ReplyError> {
        let operation = Operation::new(ResourceKind::Node, Verb::Action("send_text".into()))
            .on(node_target(&command.run_id, &command.node_id))
            .in_projects(self.projects.projects_of_run(&command.run_id).await);
        authorize(self.host.as_ref(), actor, &operation).map_err(ReplyError::Refused)?;
        if command.text.trim().is_empty() {
            return Err(ReplyError::Empty);
        }
        if command.text.len() > REPLY_MAX_BYTES {
            return Err(ReplyError::TooLong);
        }
        let _turn = self.one_at_a_time.lock().await;
        // A node set aside holds no session: its answer resumes its Run.
        if let Some(kept) = self.kept_if_set_aside(actor, &command).await? {
            return Ok(kept);
        }
        // The Run's turn up to the paste: no Mise de côté stops the session
        // that receives it.
        let run_turn = self.waits.hold_turn(&command.run_id).await;
        let live = live_node_session(
            self.waits.as_ref(),
            self.tmux.as_ref(),
            &command.run_id,
            &command.node_id,
            command.iter,
        )
        .await;
        let (iter, session) = match live {
            Ok(live) => live,
            Err((refusal, iter)) => {
                // Set aside meanwhile: kept, as above.
                drop(run_turn);
                if let Some(kept) = self.kept_if_set_aside(actor, &command).await? {
                    return Ok(kept);
                }
                return Err(ReplyError::Session(refusal, iter));
            }
        };

        self.deliver(&command, iter, &session).await?;
        let resumed = self.lift(actor, &command, iter, &session).await;
        let pilot_elsewhere = self
            .terminals
            .driven_elsewhere(&session, command.poste.as_deref());
        info!(
            "Run {}: a reply of {} bytes reached {} iter-{iter}{}",
            command.run_id,
            command.text.len(),
            command.node_id,
            if resumed { ", which resumed" } else { "" }
        );
        Ok(Replied {
            iter,
            resumed,
            pilot_elsewhere,
            set_aside: None,
        })
    }

    /// Hand the text over, without Enter, then press Enter.
    ///
    /// Typed through the harness's Profil de saisie when the screen shows the
    /// input box and no other poste drives the terminal: what the input held
    /// is emptied first, so nothing of an earlier text goes with it. Otherwise
    /// one bracketed paste, as before CORE-488 and for a harness without a
    /// profile: a native question takes it as one input, never as keys a
    /// letter or a digit of which would pick an option; and a pilot's text in
    /// progress is neither erased nor mixed with keys typed for seconds — it
    /// goes with the Réponse, as one turn. A `script` node, the one session
    /// that runs no harness, was refused before.
    ///
    /// Refused, nothing sent, when the screen read shows neither the input
    /// box nor an open native question: a dialog of the harness.
    async fn deliver(
        &self,
        command: &ReplyCommand,
        iter: i64,
        session: &str,
    ) -> Result<(), ReplyError> {
        let _typing = self.typing.lock(session).await;
        let profile = self
            .inputs
            .input_profile(&command.run_id, &command.node_id)
            .await;
        let screen = profile.as_ref().and_then(|profile| {
            if self
                .terminals
                .driven_elsewhere(session, command.poste.as_deref())
            {
                return None;
            }
            Some((profile, self.tmux.capture(session)?))
        });
        let held = match screen {
            Some((profile, screen)) => match profile.read(&screen) {
                Some(held) => Some((profile, held)),
                None if self.native_question_open(command, iter).await => None,
                None => {
                    info!(
                        "Run {}: a reply to {} iter-{iter} is refused, a dialog holds its screen",
                        command.run_id, command.node_id
                    );
                    return Err(ReplyError::HarnessDialog);
                }
            },
            None => None,
        };
        let handed = match held {
            Some((profile, held)) => {
                let mut keys = profile.clear_keys(held.lines);
                keys.extend(profile.type_keys(&command.text));
                let typed = press(self.tmux.as_ref(), session, &keys, self.pace).await;
                if typed && !self.pace.is_zero() {
                    tokio::time::sleep(self.pace).await;
                }
                typed
            }
            None => self.tmux.paste_without_enter(session, &command.text),
        };
        if handed && self.tmux.press_enter(session) {
            Ok(())
        } else {
            Err(ReplyError::Failed(session.to_string()))
        }
    }

    /// Whether the transcript of `(node, iter)` shows a native question with
    /// no answer yet: its dialog is the one on screen.
    async fn native_question_open(&self, command: &ReplyCommand, iter: i64) -> bool {
        matches!(
            self.questions
                .last_question(&command.run_id, &command.node_id, iter)
                .await,
            Ok(QuestionLookup::Read { last: Some(last), .. }) if last.pending
        )
    }

    /// The Réponse kept, when its node waits set aside: the Reprise of its
    /// Run asked.
    async fn kept_if_set_aside(
        &self,
        actor: &Actor,
        command: &ReplyCommand,
    ) -> Result<Option<Replied>, ReplyError> {
        let set_aside = self
            .waits
            .resume_set_aside(
                actor,
                &command.run_id,
                &command.node_id,
                command.iter,
                &command.text,
                SOURCE,
            )
            .await
            .map_err(ReplyError::NotKept)?;
        Ok(set_aside.map(|set_aside| {
            info!(
                "Run {}: a reply to {}, set aside, is kept; its Reprise is {}",
                command.run_id, command.node_id, set_aside.phase
            );
            Replied {
                iter: set_aside.iter,
                resumed: true,
                pilot_elsewhere: false,
                set_aside: Some(set_aside),
            }
        }))
    }

    /// Lift the wait `(node, iter)` shows, when a person's answer lifts it
    /// (a declared wait, a turn end, a completion not released). Whether it
    /// did.
    async fn lift(&self, actor: &Actor, command: &ReplyCommand, iter: i64, session: &str) -> bool {
        let waits = match self
            .waits
            .wait_facts(&command.run_id, &command.node_id)
            .await
        {
            Ok(Some(facts)) => facts.node.is_some_and(|node| liftable(&node, iter)),
            _ => false,
        };
        if !waits {
            return false;
        }
        let recorded = self
            .waits
            .record_resumed(
                &command.run_id,
                &command.node_id,
                iter,
                serde_json::json!({ "source": SOURCE, "actor": actor }),
            )
            .await;
        if let Err(e) = recorded {
            warn!(
                "Run {}: {} iter-{iter} received the reply but its resumption was not recorded: {e}",
                command.run_id, command.node_id
            );
            return false;
        }
        // The keystrokes typed before are answered: the next wait starts clean.
        self.typed.forget(session);
        true
    }
}
