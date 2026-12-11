//! CORE-366: a card of the Mode Conversation answers the native question
//! waiting in a node's session — PDO types the keys of the harness's dialog;
//! every refusal is named and types nothing.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use pdo_harness::probes::{Keystroke, QuestionAnswer};
use pdo_harness::registry::{CLAUDE, PI};
use pdo_harness::transcript::{LastQuestion, NativeQuestion, QuestionItem, QuestionOption};
use pdo_kernel::{Actor, ResourceKind, Verb};
use pdo_session::application::answer_question::{
    AnswerQuestion, AnswerQuestionCommand, AnswerQuestionError, QuestionAnswered,
};
use pdo_session::application::ports::{BoxFuture, NodeQuestions, QuestionLookup};
use pdo_session::domain::declared_wait::{
    AwaitingMarker, IterationFacts, NodeWaitFacts, WaitFacts, WaitRefusal,
};
use pdo_session::domain::names::node_session_name;

use crate::fakes::{FakeTmux, Host, Waits};

const RUN: &str = "20261130-100000-a11ce01";
const NODE: &str = "design";

/// The node, live on `iter`, waiting (`cause`) or not.
fn facts(iter: i64, cause: Option<&str>) -> WaitFacts {
    WaitFacts {
        run_live: true,
        defined: true,
        is_script: false,
        node: Some(NodeWaitFacts {
            iter,
            awaiting: cause.is_some(),
            marker: cause.map(|cause| AwaitingMarker {
                cause: cause.into(),
                message: Some("Which layout?".into()),
                proposed: Default::default(),
            }),
            iterations: (1..=iter)
                .map(|i| IterationFacts {
                    iter: i,
                    holds_session: i == iter,
                    interactive: true,
                })
                .collect(),
        }),
    }
}

fn question(text: &str, options: &[&str], multi_select: bool) -> QuestionItem {
    QuestionItem {
        header: String::new(),
        question: text.into(),
        multi_select,
        options: options
            .iter()
            .map(|label| QuestionOption {
                label: (*label).into(),
                description: String::new(),
                preview: None,
            })
            .collect(),
    }
}

fn last(index: u32, pending: bool, questions: Vec<QuestionItem>) -> Option<LastQuestion> {
    Some(LastQuestion {
        index,
        pending,
        question: NativeQuestion {
            questions,
            answers: None,
        },
    })
}

/// The transcript as the run side reads it.
struct Questions(Mutex<Result<QuestionLookup, String>>);

impl Questions {
    fn read(harness: &str, last: Option<LastQuestion>) -> Arc<Self> {
        Arc::new(Self(Mutex::new(Ok(QuestionLookup::Read {
            harness: harness.into(),
            last,
        }))))
    }
}

impl NodeQuestions for Questions {
    fn last_question<'a>(
        &'a self,
        _run_id: &'a str,
        _node_id: &'a str,
        _iter: i64,
    ) -> BoxFuture<'a, Result<QuestionLookup, String>> {
        let answer = self.0.lock().unwrap().clone();
        Box::pin(async move { answer })
    }
}

struct World {
    tmux: Arc<FakeTmux>,
    use_case: AnswerQuestion,
    host: Arc<Host>,
}

impl World {
    fn new(facts: WaitFacts, questions: Arc<Questions>, host: Arc<Host>) -> Self {
        let iter = facts.node.as_ref().map(|n| n.iter).unwrap_or(1);
        let tmux = FakeTmux::with_sessions(&[&node_session_name(RUN, NODE, iter)]);
        let use_case = AnswerQuestion::new(
            Waits::with(RUN, NODE, facts),
            questions,
            tmux.clone(),
            host.clone(),
        )
        .with_pace(Duration::ZERO);
        Self {
            tmux,
            use_case,
            host,
        }
    }

    /// A claude node waiting on its native question (entry 7, three options).
    fn waiting() -> Self {
        Self::new(
            facts(1, Some("declared")),
            Questions::read(
                CLAUDE,
                last(
                    7,
                    true,
                    vec![question("Which layout?", &["A", "B", "C"], false)],
                ),
            ),
            Host::allowing(),
        )
    }

    async fn answer(
        &self,
        index: Option<u32>,
        answers: Vec<QuestionAnswer>,
    ) -> Result<QuestionAnswered, AnswerQuestionError> {
        self.use_case
            .execute(
                &Actor::LocalOperator,
                AnswerQuestionCommand {
                    run_id: RUN.into(),
                    node_id: NODE.into(),
                    iter: None,
                    index,
                    answers,
                },
            )
            .await
    }

    fn keys(&self) -> Vec<Keystroke> {
        self.tmux
            .keystrokes
            .lock()
            .unwrap()
            .iter()
            .map(|(_, key)| key.clone())
            .collect()
    }
}

fn pick(choices: &[usize]) -> QuestionAnswer {
    QuestionAnswer {
        choices: choices.to_vec(),
        other: None,
    }
}

#[tokio::test]
async fn a_click_types_the_key_of_the_option_into_the_node_session() {
    let world = World::waiting();
    let done = world.answer(Some(7), vec![pick(&[1])]).await;
    assert_eq!(done, Ok(QuestionAnswered { iter: 1, index: 7 }));
    assert_eq!(world.keys(), vec![Keystroke::Key("2")]);
    let sessions: Vec<String> = world
        .tmux
        .keystrokes
        .lock()
        .unwrap()
        .iter()
        .map(|(s, _)| s.clone())
        .collect();
    assert_eq!(sessions, vec![node_session_name(RUN, NODE, 1)]);
    // Authorized as writing into the node's input: no take-over needed.
    let asked = world.host.asked();
    assert_eq!(asked[0].resource, ResourceKind::Node);
    assert_eq!(asked[0].verb, Verb::Action("send_text".into()));
}

#[tokio::test]
async fn several_questions_and_a_multiple_choice_type_the_whole_dialog() {
    let world = World::new(
        facts(1, Some("declared")),
        Questions::read(
            CLAUDE,
            last(
                3,
                true,
                vec![
                    question("Which layout?", &["A", "B"], false),
                    question("Which entries?", &["X", "Y", "Z"], true),
                ],
            ),
        ),
        Host::allowing(),
    );
    world
        .answer(None, vec![pick(&[0]), pick(&[0, 2])])
        .await
        .unwrap();
    use Keystroke::Key;
    assert_eq!(
        world.keys(),
        vec![
            Key("1"),
            Key("1"),
            Key("3"),
            Key("Down"),
            Key("Down"),
            Key("Down"),
            Key("Down"),
            Key("Enter"),
            Key("1"),
        ]
    );
}

#[tokio::test]
async fn a_question_already_answered_or_left_behind_is_refused() {
    let world = World::new(
        facts(1, Some("declared")),
        Questions::read(CLAUDE, last(7, false, vec![question("Q?", &["A"], false)])),
        Host::allowing(),
    );
    assert_eq!(
        world.answer(None, vec![pick(&[0])]).await,
        Err(AnswerQuestionError::AlreadyAnswered)
    );
    // A card left on an older question, while a newer one waits.
    let world = World::waiting();
    assert_eq!(
        world.answer(Some(2), vec![pick(&[0])]).await,
        Err(AnswerQuestionError::AlreadyAnswered)
    );
    assert_eq!(
        world.answer(Some(9), vec![pick(&[0])]).await,
        Err(AnswerQuestionError::NoPendingQuestion)
    );
    assert!(world.keys().is_empty());
}

/// The transcript and the hook catch up after the keys: a second answer in
/// between would type into the agent's input, the dialog closed.
#[tokio::test]
async fn a_second_answer_before_the_transcript_catches_up_is_refused() {
    let world = World::waiting();
    world.answer(Some(7), vec![pick(&[0])]).await.unwrap();
    assert_eq!(
        world.answer(Some(7), vec![pick(&[1])]).await,
        Err(AnswerQuestionError::AlreadyAnswered)
    );
    assert_eq!(world.keys(), vec![Keystroke::Key("1")]);
}

#[tokio::test]
async fn no_question_or_a_harness_without_one_is_refused() {
    let none = World::new(
        facts(1, Some("declared")),
        Questions::read(CLAUDE, None),
        Host::allowing(),
    );
    assert_eq!(
        none.answer(None, vec![pick(&[0])]).await,
        Err(AnswerQuestionError::NoPendingQuestion)
    );
    let pi = World::new(
        facts(1, Some("declared")),
        Questions::read(PI, last(1, true, vec![question("Q?", &["A"], false)])),
        Host::allowing(),
    );
    assert_eq!(
        pi.answer(None, vec![pick(&[0])]).await,
        Err(AnswerQuestionError::NoNativeQuestion)
    );
    let unread = World::new(
        facts(1, Some("declared")),
        Arc::new(Questions(Mutex::new(Ok(QuestionLookup::NoTranscript)))),
        Host::allowing(),
    );
    assert_eq!(
        unread.answer(None, vec![pick(&[0])]).await,
        Err(AnswerQuestionError::NoNativeQuestion)
    );
    assert!(none.keys().is_empty() && pi.keys().is_empty() && unread.keys().is_empty());
}

#[tokio::test]
async fn a_question_no_wait_of_the_hook_holds_is_answered_in_the_terminal() {
    for cause in [None, Some("turn_ended"), Some("completion_not_released")] {
        let world = World::new(
            facts(1, cause),
            Questions::read(CLAUDE, last(4, true, vec![question("Q?", &["A"], false)])),
            Host::allowing(),
        );
        assert_eq!(
            world.answer(None, vec![pick(&[0])]).await,
            Err(AnswerQuestionError::NotHeld),
            "{cause:?}"
        );
        assert!(world.keys().is_empty());
    }
}

#[tokio::test]
async fn answers_that_do_not_fit_type_nothing() {
    let world = World::waiting();
    let outcome = world.answer(None, vec![pick(&[0, 1])]).await;
    assert!(
        matches!(outcome, Err(AnswerQuestionError::Invalid(_))),
        "{outcome:?}"
    );
    let outcome = world.answer(None, vec![]).await;
    assert!(
        matches!(outcome, Err(AnswerQuestionError::Invalid(_))),
        "{outcome:?}"
    );
    assert!(world.keys().is_empty());
}

#[tokio::test]
async fn a_dead_session_a_refused_right_or_tmux_refusing_a_key_are_named() {
    let world = World::waiting();
    world.tmux.sessions.lock().unwrap().clear();
    assert_eq!(
        world.answer(None, vec![pick(&[0])]).await,
        Err(AnswerQuestionError::Session(
            WaitRefusal::NodeSessionNotLive,
            1
        ))
    );

    let refused = World::new(
        facts(1, Some("declared")),
        Questions::read(CLAUDE, None),
        Host::refusing(),
    );
    let outcome = refused.answer(None, vec![pick(&[0])]).await;
    assert!(
        matches!(outcome, Err(AnswerQuestionError::Refused(_))),
        "{outcome:?}"
    );

    let world = World::waiting();
    *world.tmux.refuse_keys.lock().unwrap() = true;
    assert_eq!(
        world.answer(None, vec![pick(&[0])]).await,
        Err(AnswerQuestionError::KeysFailed(node_session_name(
            RUN, NODE, 1
        )))
    );

    let unreadable = World::new(
        facts(1, Some("declared")),
        Arc::new(Questions(Mutex::new(Err("disk".into())))),
        Host::allowing(),
    );
    assert_eq!(
        unreadable.answer(None, vec![pick(&[0])]).await,
        Err(AnswerQuestionError::Unreadable("disk".into()))
    );
}
