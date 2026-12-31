//! The agent's input of a node (CORE-488): written (emptied, then typed, no
//! Enter) and taken (read, then emptied) through the Profil de saisie of its
//! harness; refused when another poste drives the terminal, when the harness
//! declares no profile, or when the screen shows no input box.

use std::sync::Arc;
use std::time::Duration;

use pdo_harness::probes::Keystroke;
use pdo_kernel::{Actor, ResourceKind, Verb};
use pdo_session::application::agent_input::{
    AgentInput, InputError, InputTaken, TakeInputCommand, WriteInputCommand,
};
use pdo_session::application::declared_wait::TypedInput;
use pdo_session::application::shared_terminal::SharedTerminalRegistry;
use pdo_session::domain::declared_wait::{IterationFacts, NodeWaitFacts, WaitFacts, WaitRefusal};
use pdo_session::domain::names::node_session_name;
use tokio::sync::mpsc;

use crate::fakes::{claude_screen, FakeTmux, Host, InP1, Inputs, Waits, RUN_IN_P1};

const RUN: &str = RUN_IN_P1;
const NODE: &str = "worker";

fn facts() -> WaitFacts {
    WaitFacts {
        run_live: true,
        defined: true,
        is_script: false,
        node: Some(NodeWaitFacts {
            iter: 1,
            awaiting: false,
            marker: None,
            iterations: vec![IterationFacts {
                iter: 1,
                holds_session: true,
                interactive: true,
                wait: None,
            }],
        }),
    }
}

struct World {
    tmux: Arc<FakeTmux>,
    host: Arc<Host>,
    terminals: Arc<SharedTerminalRegistry>,
    input: AgentInput,
}

impl World {
    fn new(inputs: Arc<Inputs>, host: Arc<Host>, screen: &str) -> Self {
        let session = node_session_name(RUN, NODE, 1);
        let tmux = FakeTmux::with_sessions(&[&session]);
        tmux.sessions
            .lock()
            .unwrap()
            .insert(session, screen.to_string());
        let terminals: Arc<SharedTerminalRegistry> = Arc::default();
        let typed = Arc::new(TypedInput::default());
        let input = AgentInput::new(
            Waits::with(RUN, NODE, facts()),
            tmux.clone(),
            typed.clone(),
            host.clone(),
        )
        .with_projects(Arc::new(InP1))
        .with_terminals(terminals.clone())
        .with_inputs(inputs)
        .with_pace(Duration::ZERO);
        Self {
            tmux,
            host,
            terminals,
            input,
        }
    }

    fn show(&self, poste: &str, actor: Actor) -> mpsc::UnboundedReceiver<String> {
        let (tx, rx) = mpsc::unbounded_channel();
        self.terminals.join(
            &node_session_name(RUN, NODE, 1),
            Some(poste.into()),
            actor,
            tx,
        );
        rx
    }

    fn keys(&self) -> Vec<Keystroke> {
        self.tmux
            .keystrokes
            .lock()
            .unwrap()
            .iter()
            .map(|(_, k)| k.clone())
            .collect()
    }
}

fn write(text: &str, poste: Option<&str>) -> WriteInputCommand {
    WriteInputCommand {
        run_id: RUN.into(),
        node_id: NODE.into(),
        iter: None,
        text: text.into(),
        poste: poste.map(str::to_string),
    }
}

fn take(poste: Option<&str>) -> TakeInputCommand {
    TakeInputCommand {
        run_id: RUN.into(),
        node_id: NODE.into(),
        iter: None,
        poste: poste.map(str::to_string),
    }
}

fn key(k: &'static str) -> Keystroke {
    Keystroke::Key(k)
}

fn text(t: &str) -> Keystroke {
    Keystroke::Text(t.into())
}

#[tokio::test]
async fn writing_empties_the_input_then_types_the_text_without_enter() {
    let world = World::new(
        Inputs::claude(),
        Host::allowing(),
        &claude_screen(&["left over"]),
    );

    let written = world
        .input
        .write(
            &Actor::LocalOperator,
            write("Keep 30 days.\nAnd <log> it.", Some("A")),
        )
        .await;

    assert_eq!(written, Ok(1));
    assert_eq!(
        world.keys(),
        vec![
            key("Down"),
            key("End"),
            key("C-u"),
            key("BSpace"),
            key("C-u"),
            key("BSpace"),
            text("Keep 30 days."),
            key("C-j"),
            text("And <log> it."),
        ]
    );
    assert!(
        world.tmux.entered.lock().unwrap().is_empty(),
        "never an Enter"
    );
    assert!(world.tmux.pasted_without_enter.lock().unwrap().is_empty());
    // The right of sending text into the node's terminal.
    let asked = world.host.asked();
    assert_eq!(asked[0].resource, ResourceKind::Node);
    assert_eq!(asked[0].verb, Verb::Action("send_text".into()));
}

#[tokio::test]
async fn taking_reads_the_input_then_empties_it() {
    let world = World::new(
        Inputs::claude(),
        Host::allowing(),
        &claude_screen(&["Keep 30 days.", "And log it, completed."]),
    );

    let taken = world
        .input
        .take(&Actor::LocalOperator, take(Some("A")))
        .await;

    assert_eq!(
        taken,
        Ok(InputTaken {
            iter: 1,
            text: "Keep 30 days.\nAnd log it, completed.".into(),
        })
    );
    assert_eq!(
        world.keys(),
        vec![
            key("Down"),
            key("Down"),
            key("End"),
            key("C-u"),
            key("BSpace"),
            key("C-u"),
            key("BSpace"),
            key("C-u"),
            key("BSpace"),
        ]
    );
    assert!(world.tmux.entered.lock().unwrap().is_empty());
}

#[tokio::test]
async fn taking_an_empty_input_types_nothing() {
    let world = World::new(Inputs::claude(), Host::allowing(), &claude_screen(&[]));
    let taken = world.input.take(&Actor::LocalOperator, take(None)).await;
    assert_eq!(
        taken,
        Ok(InputTaken {
            iter: 1,
            text: String::new()
        })
    );
    assert!(world.keys().is_empty());
}

#[tokio::test]
async fn a_terminal_another_poste_drives_is_neither_written_nor_taken() {
    let world = World::new(
        Inputs::claude(),
        Host::allowing(),
        &claude_screen(&["hers"]),
    );
    let _alice = world.show("A", Actor::LocalOperator);

    // Poste B does not show the terminal: A, alone on it, drives it.
    match world
        .input
        .write(&Actor::LocalOperator, write("mine", Some("B")))
        .await
    {
        Err(InputError::NotPilot(pilot)) => assert_eq!(pilot.poste, "A"),
        other => panic!("{other:?}"),
    }
    let _bob = world.show("B", Actor::LocalOperator);
    match world
        .input
        .take(&Actor::LocalOperator, take(Some("B")))
        .await
    {
        Err(InputError::NotPilot(pilot)) => assert_eq!(pilot.poste, "A"),
        other => panic!("{other:?}"),
    }
    assert!(world.keys().is_empty(), "nothing typed");

    // The pilot's own poste writes.
    assert_eq!(
        world
            .input
            .write(&Actor::LocalOperator, write("mine", Some("A")))
            .await,
        Ok(1)
    );
}

#[tokio::test]
async fn a_harness_without_a_profile_is_not_supported() {
    let world = World::new(Inputs::none(), Host::allowing(), &claude_screen(&["x"]));
    assert_eq!(
        world.input.take(&Actor::LocalOperator, take(None)).await,
        Err(InputError::NoProfile)
    );
    assert_eq!(
        world
            .input
            .write(&Actor::LocalOperator, write("draft", None))
            .await,
        Err(InputError::NoProfile)
    );
    assert_eq!(InputError::NoProfile.slug(), "input_not_supported");
    assert!(world.keys().is_empty());
}

#[tokio::test]
async fn a_screen_without_an_input_box_is_left_alone() {
    let world = World::new(
        Inputs::claude(),
        Host::allowing(),
        "Do you trust the files in this folder?\n❯ 1. Yes\n  2. No",
    );
    assert_eq!(
        world
            .input
            .write(&Actor::LocalOperator, write("draft", None))
            .await,
        Err(InputError::Unreadable)
    );
    assert_eq!(
        world.input.take(&Actor::LocalOperator, take(None)).await,
        Err(InputError::Unreadable)
    );
    assert!(world.keys().is_empty());
}

#[tokio::test]
async fn a_refused_actor_or_a_node_without_a_session_types_nothing() {
    let world = World::new(Inputs::claude(), Host::refusing(), &claude_screen(&[]));
    assert!(matches!(
        world
            .input
            .write(&Actor::LocalOperator, write("draft", None))
            .await,
        Err(InputError::Refused(_))
    ));
    assert!(matches!(
        world.input.take(&Actor::LocalOperator, take(None)).await,
        Err(InputError::Refused(_))
    ));

    let world = World::new(Inputs::claude(), Host::allowing(), &claude_screen(&[]));
    world.tmux.sessions.lock().unwrap().clear();
    assert_eq!(
        world.input.take(&Actor::LocalOperator, take(None)).await,
        Err(InputError::Session(WaitRefusal::NodeSessionNotLive, 1))
    );
    assert!(world.keys().is_empty());
}
