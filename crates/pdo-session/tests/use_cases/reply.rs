//! The Réponse from a node's panel (CORE-365): typed through the harness's
//! Profil de saisie (CORE-488), else pasted, as is and submitted, at any
//! moment of a live session, spectator included, taking no control; it lifts
//! the wait a person's answer lifts; refused by name on a `script` node or a
//! node with no live session.

use std::sync::Arc;

use pdo_kernel::{Actor, ResourceKind, Verb};
use pdo_session::application::declared_wait::TypedInput;
use pdo_session::application::reply::{Replied, Reply, ReplyCommand, ReplyError, REPLY_MAX_BYTES};
use pdo_session::application::shared_terminal::SharedTerminalRegistry;
use pdo_session::domain::declared_wait::{
    AwaitingMarker, IterationFacts, NodeWaitFacts, WaitFacts, WaitRefusal,
};
use pdo_session::domain::names::node_session_name;
use tokio::sync::mpsc;

use crate::fakes::{FakeTmux, Host, InP1, Waits, RUN_IN_P1};

const RUN: &str = RUN_IN_P1;
const NODE: &str = "worker";

fn named(id: &str) -> Actor {
    Actor::Identified {
        namespace: "test".into(),
        id: id.into(),
    }
}

/// A node at its iteration `iter`, waiting on `cause` (none: in the middle of
/// its agent's turn).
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
                message: Some("Which retention?".into()),
                proposed: Default::default(),
            }),
            iterations: (1..=iter)
                .map(|i| IterationFacts {
                    iter: i,
                    holds_session: i == iter,
                    interactive: true,
                    wait: None,
                })
                .collect(),
        }),
    }
}

struct World {
    waits: Arc<Waits>,
    tmux: Arc<FakeTmux>,
    host: Arc<Host>,
    typed: Arc<TypedInput>,
    terminals: Arc<SharedTerminalRegistry>,
}

impl World {
    fn new(facts: WaitFacts, host: Arc<Host>) -> Self {
        let iter = facts.node.as_ref().map(|n| n.iter).unwrap_or(1);
        Self {
            waits: Waits::with(RUN, NODE, facts),
            tmux: FakeTmux::with_sessions(&[&node_session_name(RUN, NODE, iter)]),
            host,
            typed: Arc::new(TypedInput::default()),
            terminals: Arc::default(),
        }
    }

    /// `poste` shows the terminal of the node's iteration `iter`, as `actor`.
    fn show(&self, iter: i64, poste: &str, actor: Actor) -> mpsc::UnboundedReceiver<String> {
        let (tx, rx) = mpsc::unbounded_channel();
        self.terminals.join(
            &node_session_name(RUN, NODE, iter),
            Some(poste.into()),
            actor,
            tx,
        );
        rx
    }

    async fn reply(&self, actor: Actor, command: ReplyCommand) -> Result<Replied, ReplyError> {
        Reply::new(
            self.waits.clone(),
            self.tmux.clone(),
            self.typed.clone(),
            self.host.clone(),
        )
        .with_projects(Arc::new(InP1))
        .with_terminals(self.terminals.clone())
        .execute(&actor, command)
        .await
    }

    /// What reached the panes: the pastes, then the Enters.
    fn written(&self) -> (Vec<(String, String)>, Vec<String>) {
        (
            self.tmux.pasted_without_enter.lock().unwrap().clone(),
            self.tmux.entered.lock().unwrap().clone(),
        )
    }

    fn nothing_written(&self) -> bool {
        let (pasted, entered) = self.written();
        pasted.is_empty() && entered.is_empty() && self.waits.resumed.lock().unwrap().is_empty()
    }
}

fn command(text: &str, iter: Option<i64>, poste: Option<&str>) -> ReplyCommand {
    ReplyCommand {
        run_id: RUN.into(),
        node_id: NODE.into(),
        iter,
        text: text.into(),
        poste: poste.map(str::to_string),
    }
}

#[tokio::test]
async fn a_reply_to_a_waiting_node_is_submitted_as_is_and_resumes_it() {
    let world = World::new(facts(2, Some("declared")), Host::allowing());
    let session = node_session_name(RUN, NODE, 2);

    let replied = world
        .reply(
            named("bob"),
            command("Keep 30 days.\nAnd log it.", None, None),
        )
        .await;

    assert_eq!(
        replied,
        Ok(Replied {
            iter: 2,
            resumed: true,
            pilot_elsewhere: false,
            set_aside: None
        })
    );
    // As is: no runtime prefix, its line breaks kept, then one Enter.
    assert_eq!(
        world.written(),
        (
            vec![(session.clone(), "Keep 30 days.\nAnd log it.".to_string())],
            vec![session.clone()]
        )
    );
    let resumed = world.waits.resumed.lock().unwrap().clone();
    assert_eq!(
        resumed,
        vec![(
            RUN.to_string(),
            NODE.to_string(),
            2,
            serde_json::json!({
                "source": "reply",
                "actor": { "kind": "identified", "namespace": "test", "id": "bob" },
            })
        )]
    );
    // No take-over: the Run's log keeps no change of pilot.
    assert!(world.waits.gestures.lock().unwrap().is_empty());
    // The right asked is the one of sending text into the node's terminal, in
    // the Projets of its Run.
    let asked = world.host.asked();
    assert_eq!(asked.len(), 1, "{asked:#?}");
    assert_eq!(asked[0].resource, ResourceKind::Node);
    assert_eq!(asked[0].verb, Verb::Action("send_text".into()));
    assert_eq!(
        asked[0].target.as_deref(),
        Some(format!("{RUN}/{NODE}").as_str())
    );
    assert_eq!(asked[0].projects, ["p1"]);
}

#[tokio::test]
async fn every_wait_a_person_answers_is_lifted() {
    for cause in ["declared", "turn_ended", "completion_not_released"] {
        let world = World::new(facts(1, Some(cause)), Host::allowing());
        let replied = world.reply(named("bob"), command("ok", None, None)).await;
        assert!(
            matches!(replied, Ok(Replied { resumed: true, .. })),
            "{cause}: {replied:?}"
        );
    }
}

#[tokio::test]
async fn a_reply_during_the_agent_s_turn_is_queued_and_resumes_nothing() {
    let world = World::new(facts(1, None), Host::allowing());
    let replied = world
        .reply(named("bob"), command("also check the logs", None, None))
        .await;
    assert_eq!(
        replied,
        Ok(Replied {
            iter: 1,
            resumed: false,
            pilot_elsewhere: false,
            set_aside: None
        })
    );
    let (pasted, entered) = world.written();
    assert_eq!(pasted.len(), 1);
    assert_eq!(entered.len(), 1);
    assert!(world.waits.resumed.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_node_waiting_on_its_children_receives_the_reply_but_does_not_resume() {
    let world = World::new(facts(1, Some("children_pending")), Host::allowing());
    let replied = world.reply(named("bob"), command("hi", None, None)).await;
    assert!(
        matches!(replied, Ok(Replied { resumed: false, .. })),
        "{replied:?}"
    );
    assert!(world.waits.resumed.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_spectator_replies_and_the_pilot_keeps_the_terminal() {
    let world = World::new(facts(1, Some("declared")), Host::allowing());
    let session = node_session_name(RUN, NODE, 1);
    let _alice = world.show(1, "A", named("alice"));
    let _bob = world.show(1, "B", named("bob"));

    let replied = world
        .reply(named("bob"), command("go on", None, Some("B")))
        .await;

    assert_eq!(
        replied,
        Ok(Replied {
            iter: 1,
            resumed: true,
            pilot_elsewhere: true,
            set_aside: None
        })
    );
    // Alice still pilots: neither the shared terminal nor the log changed hands.
    assert_eq!(world.terminals.driver(&session), Some(named("alice")));
    assert!(world.waits.gestures.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_pilot_s_own_reply_is_not_elsewhere() {
    let world = World::new(facts(1, None), Host::allowing());
    let _alice = world.show(1, "A", named("alice"));
    let replied = world
        .reply(named("alice"), command("go on", None, Some("A")))
        .await;
    assert!(
        matches!(
            replied,
            Ok(Replied {
                pilot_elsewhere: false,
                ..
            })
        ),
        "{replied:?}"
    );
}

#[tokio::test]
async fn a_node_without_a_live_session_refuses_by_name_and_nothing_is_sent() {
    let mut script = facts(1, None);
    script.is_script = true;
    let mut ended = facts(1, None);
    ended.run_live = false;
    let cases = [
        ("script", script, None, WaitRefusal::NodeIsScript),
        ("run ended", ended, None, WaitRefusal::RunNotLive),
        (
            "older iteration",
            facts(2, None),
            Some(1),
            WaitRefusal::NodeSessionNotLive,
        ),
    ];
    for (case, facts, iter, expected) in cases {
        let world = World::new(facts, Host::allowing());
        let replied = world.reply(named("bob"), command("hi", iter, None)).await;
        assert!(
            matches!(&replied, Err(ReplyError::Session(refusal, _)) if *refusal == expected),
            "{case}: {replied:?}"
        );
        assert!(world.nothing_written(), "{case}");
    }

    // The projection says it runs, tmux says the session died.
    let world = World::new(facts(1, Some("declared")), Host::allowing());
    world.tmux.sessions.lock().unwrap().clear();
    let replied = world.reply(named("bob"), command("hi", None, None)).await;
    assert!(
        matches!(
            &replied,
            Err(ReplyError::Session(WaitRefusal::NodeSessionNotLive, 1))
        ),
        "{replied:?}"
    );
    assert!(world.nothing_written());
}

#[tokio::test]
async fn a_refused_actor_a_blank_or_oversized_reply_sends_nothing() {
    let world = World::new(facts(1, Some("declared")), Host::refusing());
    let replied = world.reply(named("eve"), command("hi", None, None)).await;
    assert!(
        matches!(replied, Err(ReplyError::Refused(_))),
        "{replied:?}"
    );
    assert!(world.nothing_written());

    let world = World::new(facts(1, Some("declared")), Host::allowing());
    assert_eq!(
        world.reply(named("bob"), command(" \n ", None, None)).await,
        Err(ReplyError::Empty)
    );
    let long = "x".repeat(REPLY_MAX_BYTES + 1);
    assert_eq!(
        world.reply(named("bob"), command(&long, None, None)).await,
        Err(ReplyError::TooLong)
    );
    assert!(world.nothing_written());
}

#[tokio::test]
async fn a_paste_tmux_refuses_is_named_and_resumes_nothing() {
    let world = World::new(facts(1, Some("declared")), Host::allowing());
    *world.tmux.refuse_paste.lock().unwrap() = true;
    let replied = world.reply(named("bob"), command("hi", None, None)).await;
    assert_eq!(
        replied,
        Err(ReplyError::Failed(node_session_name(RUN, NODE, 1)))
    );
    assert!(world.waits.resumed.lock().unwrap().is_empty());
}

/// CORE-488: on a harness with a Profil de saisie, the Réponse is typed, not
/// pasted — the agent receives exactly the text, as the person's words, no
/// `<pasted_content>` around it — after what the input held is emptied.
#[tokio::test]
async fn a_reply_to_a_harness_with_a_profile_is_typed_then_submitted() {
    use pdo_harness::probes::Keystroke;
    let world = World::new(facts(1, Some("declared")), Host::allowing());
    let session = node_session_name(RUN, NODE, 1);
    world.tmux.sessions.lock().unwrap().insert(
        session.clone(),
        crate::fakes::claude_screen(&["</pasted_content>"]),
    );
    let replied = Reply::new(
        world.waits.clone(),
        world.tmux.clone(),
        world.typed.clone(),
        world.host.clone(),
    )
    .with_projects(Arc::new(InP1))
    .with_inputs(crate::fakes::Inputs::claude())
    .with_pace(std::time::Duration::ZERO)
    .execute(
        &named("bob"),
        command("Keep <b>30</b> days.\nAnd log it.", None, None),
    )
    .await;

    assert!(replied.is_ok_and(|r| r.resumed));
    let keys: Vec<Keystroke> = world
        .tmux
        .keystrokes
        .lock()
        .unwrap()
        .iter()
        .map(|(_, k)| k.clone())
        .collect();
    assert_eq!(
        keys,
        vec![
            Keystroke::Key("Down"),
            Keystroke::Key("End"),
            Keystroke::Key("C-u"),
            Keystroke::Key("BSpace"),
            Keystroke::Key("C-u"),
            Keystroke::Key("BSpace"),
            Keystroke::Text("Keep <b>30</b> days.".into()),
            Keystroke::Key("C-j"),
            Keystroke::Text("And log it.".into()),
        ]
    );
    let (pasted, entered) = world.written();
    assert!(pasted.is_empty(), "never pasted");
    assert_eq!(entered, vec![session]);
}

/// A permission request of Claude Code where its input box was: one rule,
/// the dialog's options under a `❯` cursor, no input box.
fn permission_screen() -> String {
    [
        "● Bash(rm -rf build/)".to_string(),
        "  ⎿  Running…".to_string(),
        String::new(),
        "─".repeat(60),
        " Bash command".to_string(),
        String::new(),
        "   rm -rf build/".to_string(),
        "   Remove the build directory".to_string(),
        String::new(),
        " Do you want to proceed?".to_string(),
        " ❯ 1. Yes".to_string(),
        "   2. Yes, and don't ask again for rm commands in /work".to_string(),
        "   3. No, and tell Claude what to do differently (esc)".to_string(),
    ]
    .join("\n")
}

/// A native question of the node's transcript, its dialog open (`pending`).
fn native_question(pending: bool) -> Arc<crate::fakes::Questions> {
    use pdo_harness::transcript::{LastQuestion, NativeQuestion, QuestionItem, QuestionOption};
    crate::fakes::Questions::read(
        pdo_harness::registry::CLAUDE,
        Some(LastQuestion {
            index: 7,
            pending,
            question: NativeQuestion {
                questions: vec![QuestionItem {
                    header: String::new(),
                    question: "Which layout?".into(),
                    multi_select: false,
                    options: ["A", "B"]
                        .iter()
                        .map(|label| QuestionOption {
                            label: (*label).into(),
                            description: String::new(),
                            preview: None,
                        })
                        .collect(),
                }],
                answers: None,
            },
        }),
    )
}

impl World {
    /// The Réponse on a Claude Code node at its iteration 1 whose pane shows `screen`, its
    /// transcript read through `questions`.
    async fn reply_on_screen(
        &self,
        screen: String,
        questions: Arc<crate::fakes::Questions>,
        actor: Actor,
        command: ReplyCommand,
    ) -> Result<Replied, ReplyError> {
        self.tmux
            .sessions
            .lock()
            .unwrap()
            .insert(node_session_name(RUN, NODE, 1), screen);
        Reply::new(
            self.waits.clone(),
            self.tmux.clone(),
            self.typed.clone(),
            self.host.clone(),
        )
        .with_projects(Arc::new(InP1))
        .with_terminals(self.terminals.clone())
        .with_inputs(crate::fakes::Inputs::claude())
        .with_questions(questions)
        .with_pace(std::time::Duration::ZERO)
        .execute(&actor, command)
        .await
    }
}

/// CORE-630: a dialog of the harness holds the screen (a permission request):
/// the Réponse is refused by name, nothing reaches the pane — neither text
/// nor Enter, which would pick the dialog's default option — and the wait
/// stays.
#[tokio::test]
async fn a_reply_is_refused_while_a_harness_dialog_holds_the_screen() {
    for cause in [Some("declared"), Some("turn_ended"), None] {
        let world = World::new(facts(1, cause), Host::allowing());
        let replied = world
            .reply_on_screen(
                permission_screen(),
                native_question(false),
                named("bob"),
                command("1", None, None),
            )
            .await;
        assert_eq!(replied, Err(ReplyError::HarnessDialog), "{cause:?}");
        assert!(world.nothing_written(), "{cause:?}");
        assert!(
            world.tmux.keystrokes.lock().unwrap().is_empty(),
            "{cause:?}: no key"
        );
    }
}

/// No transcript read for the node (or none that says a question is open):
/// a screen without its input box is a dialog all the same.
#[tokio::test]
async fn a_dialog_with_no_transcript_read_refuses_too() {
    let world = World::new(facts(1, Some("declared")), Host::allowing());
    let questions = Arc::new(crate::fakes::Questions(std::sync::Mutex::new(Ok(
        pdo_session::application::ports::QuestionLookup::NoTranscript,
    ))));
    let replied = world
        .reply_on_screen(
            permission_screen(),
            questions,
            named("bob"),
            command("go", None, None),
        )
        .await;
    assert_eq!(replied, Err(ReplyError::HarnessDialog));
    assert!(world.nothing_written());
}

/// Unchanged: the agent's native question holds the screen (it has its own
/// route of answer): the Réponse is pasted as before, one input the dialog
/// never reads as keys.
#[tokio::test]
async fn a_reply_over_a_native_question_is_pasted_as_before() {
    let world = World::new(facts(1, Some("declared")), Host::allowing());
    let session = node_session_name(RUN, NODE, 1);
    let replied = world
        .reply_on_screen(
            "Which layout?\n❯ 1. A\n  2. B".into(),
            native_question(true),
            named("bob"),
            command("Keep 2 days", None, None),
        )
        .await;
    assert!(replied.is_ok(), "{replied:?}");
    assert!(world.tmux.keystrokes.lock().unwrap().is_empty());
    assert_eq!(
        world.written(),
        (
            vec![(session.clone(), "Keep 2 days".to_string())],
            vec![session]
        )
    );
}

/// Unchanged: another poste drives the terminal — the Réponse is pasted, a
/// dialog on screen or not, as before.
#[tokio::test]
async fn a_reply_while_another_poste_drives_is_pasted_as_before() {
    let world = World::new(facts(1, None), Host::allowing());
    let session = node_session_name(RUN, NODE, 1);
    let _alice = world.show(1, "A", named("alice"));
    let replied = world
        .reply_on_screen(
            permission_screen(),
            native_question(false),
            named("bob"),
            command("from bob", None, Some("B")),
        )
        .await;
    assert!(replied.is_ok_and(|r| r.pilot_elsewhere));
    assert_eq!(world.written().0, vec![(session, "from bob".to_string())]);
}

/// The input box on screen during the agent's turn: the Réponse is typed and
/// submitted, queued as a typed message would be.
#[tokio::test]
async fn a_reply_during_the_turn_is_typed_when_the_input_shows() {
    let world = World::new(facts(1, None), Host::allowing());
    let session = node_session_name(RUN, NODE, 1);
    let replied = world
        .reply_on_screen(
            crate::fakes::claude_screen(&[]),
            native_question(false),
            named("bob"),
            command("also the logs", None, None),
        )
        .await;
    assert!(replied.is_ok_and(|r| !r.resumed));
    let keys = world.tmux.keystrokes.lock().unwrap().clone();
    assert!(
        keys.iter()
            .any(|(_, k)| *k == pdo_harness::probes::Keystroke::Text("also the logs".into())),
        "{keys:?}"
    );
    let (pasted, entered) = world.written();
    assert!(pasted.is_empty(), "never pasted");
    assert_eq!(entered, vec![session]);
}

/// A spectator's Réponse while another poste drives the terminal: pasted, so
/// the pilot's text in progress is neither erased nor mixed with typed keys.
#[tokio::test]
async fn a_spectator_s_reply_is_pasted_around_the_pilot_s_text() {
    let world = World::new(facts(1, None), Host::allowing());
    let session = node_session_name(RUN, NODE, 1);
    world.tmux.sessions.lock().unwrap().insert(
        session.clone(),
        crate::fakes::claude_screen(&["alice is typing"]),
    );
    let _alice = world.show(1, "A", named("alice"));
    let replied = Reply::new(
        world.waits.clone(),
        world.tmux.clone(),
        world.typed.clone(),
        world.host.clone(),
    )
    .with_terminals(world.terminals.clone())
    .with_inputs(crate::fakes::Inputs::claude())
    .with_pace(std::time::Duration::ZERO)
    .execute(&named("bob"), command("from bob", None, Some("B")))
    .await;
    assert!(replied.is_ok_and(|r| r.pilot_elsewhere));
    assert!(
        world.tmux.keystrokes.lock().unwrap().is_empty(),
        "nothing erased"
    );
    assert_eq!(world.written().0, vec![(session, "from bob".to_string())]);
}

/// A harness without a profile still gets the bracketed paste: PDO does not
/// read its screen, a dialog on it or not.
#[tokio::test]
async fn a_reply_to_a_harness_without_a_profile_is_pasted_as_before() {
    let world = World::new(facts(1, None), Host::allowing());
    let session = node_session_name(RUN, NODE, 1);
    world
        .tmux
        .sessions
        .lock()
        .unwrap()
        .insert(session.clone(), permission_screen());
    let replied = Reply::new(
        world.waits.clone(),
        world.tmux.clone(),
        world.typed.clone(),
        world.host.clone(),
    )
    .with_inputs(crate::fakes::Inputs::none())
    .execute(&named("bob"), command("a\nb", None, None))
    .await;
    assert!(replied.is_ok());
    assert_eq!(
        world.written(),
        (vec![(session.clone(), "a\nb".to_string())], vec![session])
    );
    assert!(world.tmux.keystrokes.lock().unwrap().is_empty());
}
