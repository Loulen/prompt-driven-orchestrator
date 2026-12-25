//! Answer a **native question** from the Mode Conversation (CORE-366): a card
//! of the thread sends the options a person picked, and PDO types, into the
//! node's session, the keys that pick them in the harness's dialog — as that
//! person would at the terminal. The dialog closes on the answer, and the
//! harness's hook after the tool lifts the wait (ADR-0110, `native_answer`).
//! Both ways coexist: the dialog stays usable at the terminal.
//!
//! Only the question that waits is answered: the latest of the transcript,
//! with no result yet, on a node whose declared wait PDO's hook holds. Every
//! refusal is named and types nothing.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use pdo_harness::probes::{question_tool, QuestionAnswer};
use pdo_kernel::authorization::{authorize, Denied};
use pdo_kernel::extension_host::ExtensionHost;
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use tokio::sync::Mutex;
use tracing::info;

use crate::application::declared_wait::node_target;
use crate::application::ports::{
    NoRunProjects, NodeQuestions, NodeWaits, QuestionLookup, RunProjects, Tmux,
};
use crate::domain::declared_wait::{live_target, WaitRefusal};
use crate::domain::names::node_session_name;
use crate::domain::secret_request::question_held;

/// The pause between two keystrokes: a TUI reads a burst of keys as one input
/// and drops what it does not recognise as a single key.
pub const KEYSTROKE_PACE: Duration = Duration::from_millis(150);

/// `POST /runs/{run_id}/nodes/{node_id}/native-question/answer`.
#[derive(Debug, Clone)]
pub struct AnswerQuestionCommand {
    pub run_id: String,
    pub node_id: String,
    /// The iteration; the node's current one when absent.
    pub iter: Option<i64>,
    /// The transcript entry of the question the card shows: a card left on an
    /// older question is refused as already answered.
    pub index: Option<u32>,
    /// One answer per question, in order.
    pub answers: Vec<QuestionAnswer>,
}

/// What was typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionAnswered {
    pub iter: i64,
    /// The transcript entry of the question answered.
    pub index: u32,
}

/// Why nothing was typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnswerQuestionError {
    Refused(Denied),
    /// The node holds no session that could take the keys.
    Session(WaitRefusal, i64),
    /// The node's harness has no native question tool PDO knows how to answer.
    NoNativeQuestion,
    /// No native question waits in the node's transcript.
    NoPendingQuestion,
    /// The question (the one the card shows) already has its answer.
    AlreadyAnswered,
    /// The question is open but no wait of PDO's hook holds it: answer it in
    /// the terminal.
    NotHeld,
    /// The answers do not fit the questions.
    Invalid(String),
    /// The transcript could not be read.
    Unreadable(String),
    /// tmux refused a keystroke into this session (some keys may be typed).
    KeysFailed(String),
}

impl AnswerQuestionError {
    /// The stable reason the route and the CLI name.
    pub fn slug(&self) -> &'static str {
        match self {
            Self::Refused(_) => "refused",
            Self::Session(wait, _) => wait.slug(),
            Self::NoNativeQuestion => "no_native_question",
            Self::NoPendingQuestion => "no_pending_question",
            Self::AlreadyAnswered => "already_answered",
            Self::NotHeld => "not_held",
            Self::Invalid(_) => "invalid_answer",
            Self::Unreadable(_) => "transcript_unreadable",
            Self::KeysFailed(_) => "keys_failed",
        }
    }
}

pub struct AnswerQuestion {
    waits: Arc<dyn NodeWaits>,
    questions: Arc<dyn NodeQuestions>,
    tmux: Arc<dyn Tmux>,
    host: Arc<dyn ExtensionHost>,
    projects: Arc<dyn RunProjects>,
    pace: Duration,
    /// One answer at a time: two answers' keys never mix.
    one_at_a_time: Mutex<()>,
    /// The question last answered in each session (its entry): the transcript
    /// and the hook catch up after the keys, so a second answer meanwhile
    /// would type into the agent's input once the dialog closed.
    answered: std::sync::Mutex<HashMap<String, u32>>,
}

impl AnswerQuestion {
    pub fn new(
        waits: Arc<dyn NodeWaits>,
        questions: Arc<dyn NodeQuestions>,
        tmux: Arc<dyn Tmux>,
        host: Arc<dyn ExtensionHost>,
    ) -> Self {
        Self {
            waits,
            questions,
            tmux,
            host,
            projects: Arc::new(NoRunProjects),
            pace: KEYSTROKE_PACE,
            one_at_a_time: Mutex::new(()),
            answered: std::sync::Mutex::default(),
        }
    }

    /// The same use case, its Operations in the Projets `projects` gives.
    pub fn with_projects(mut self, projects: Arc<dyn RunProjects>) -> Self {
        self.projects = projects;
        self
    }

    /// The same use case, pausing `pace` between two keystrokes (tests: zero).
    pub fn with_pace(mut self, pace: Duration) -> Self {
        self.pace = pace;
        self
    }

    /// Type the keys that answer the native question waiting in the session of
    /// `(run, node, iter)` with `command.answers`. Authorized as writing into
    /// the node's input (`send_text`): no take-over, a spectator may answer.
    pub async fn execute(
        &self,
        actor: &Actor,
        command: AnswerQuestionCommand,
    ) -> Result<QuestionAnswered, AnswerQuestionError> {
        let AnswerQuestionCommand {
            run_id,
            node_id,
            iter,
            index,
            answers,
        } = command;
        let operation = Operation::new(ResourceKind::Node, Verb::Action("send_text".into()))
            .on(node_target(&run_id, &node_id))
            .in_projects(self.projects.projects_of_run(&run_id).await);
        authorize(self.host.as_ref(), actor, &operation).map_err(AnswerQuestionError::Refused)?;
        let _turn = self.one_at_a_time.lock().await;

        let facts = self
            .waits
            .wait_facts(&run_id, &node_id)
            .await
            .map_err(|_| {
                AnswerQuestionError::Session(WaitRefusal::RunNotFound, iter.unwrap_or(1))
            })?;
        let iter = live_target(facts.as_ref(), iter)
            .map_err(|(wait, iter)| AnswerQuestionError::Session(wait, iter))?;
        let session = node_session_name(&run_id, &node_id, iter);
        if !self.tmux.session_exists(&session) {
            return Err(AnswerQuestionError::Session(
                WaitRefusal::NodeSessionNotLive,
                iter,
            ));
        }

        let lookup = self
            .questions
            .last_question(&run_id, &node_id, iter)
            .await
            .map_err(AnswerQuestionError::Unreadable)?;
        let QuestionLookup::Read { harness, last } = lookup else {
            return Err(AnswerQuestionError::NoNativeQuestion);
        };
        let Some(tool) = question_tool(&harness) else {
            return Err(AnswerQuestionError::NoNativeQuestion);
        };
        let Some(last) = last else {
            return Err(AnswerQuestionError::NoPendingQuestion);
        };
        match index {
            Some(asked) if asked < last.index => return Err(AnswerQuestionError::AlreadyAnswered),
            Some(asked) if asked > last.index => {
                return Err(AnswerQuestionError::NoPendingQuestion)
            }
            _ if !last.pending => return Err(AnswerQuestionError::AlreadyAnswered),
            _ => {}
        }
        if self.answered_already(&session, last.index) {
            return Err(AnswerQuestionError::AlreadyAnswered);
        }
        let held = facts
            .as_ref()
            .and_then(|f| f.node.as_ref())
            .is_some_and(|node| question_held(node, iter));
        if !held {
            return Err(AnswerQuestionError::NotHeld);
        }

        let keys = tool
            .dialog
            .answer_keys(&last.question.questions, &answers)
            .map_err(AnswerQuestionError::Invalid)?;
        for (i, key) in keys.iter().enumerate() {
            if i > 0 && !self.pace.is_zero() {
                tokio::time::sleep(self.pace).await;
            }
            if !self.tmux.send_keystroke(&session, key) {
                return Err(AnswerQuestionError::KeysFailed(session));
            }
        }
        self.answered
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(session, last.index);
        info!(
            "Run {run_id}: answered the native question #{} of {node_id} iter-{iter} on behalf of {} ({} keys)",
            last.index,
            actor.kind(),
            keys.len()
        );
        Ok(QuestionAnswered {
            iter,
            index: last.index,
        })
    }

    fn answered_already(&self, session: &str, index: u32) -> bool {
        self.answered
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(session)
            == Some(&index)
    }
}
