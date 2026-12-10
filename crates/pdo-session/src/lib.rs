//! The `session` bounded context (ADR-0079): the tmux sessions PDO runs agents,
//! shells and the library assistant in, and everything a human does with them.
//!
//! - **Lifecycle**: session names, the script a session runs, its launch, the
//!   orphan sweep (reaper).
//! - **Text**: the daemon's messages to a harness agent (`[pdo-runtime]`).
//! - **Terminal**: the PTY bridge, the shared terminal (pilot and spectators),
//!   the OS terminal pop-out, a node's pane.
//! - **Declared wait**: `pdo wait-user`, lifted by the user's Enter.
//! - **Terminal text**: a text written into a node's input on the user's
//!   gesture, without Enter.
//! - **Réponse**: a message from a node's panel, pasted and submitted into its
//!   agent's session, spectator included, taking no control (CORE-365).
//! - **Write to a Node**: a text an extension has typed and submitted into a
//!   Node that waits for a person, on behalf of an Actor (API 0.23).
//! - **Library assistant**: one authoring session per Actor, told which
//!   template its Actor has open through its focus.
//! - **Session ledger**: who started each session, who takes control of its
//!   terminal, when it ends, as the extensions are told (CORE-61).
//! - **Sessions hébergées**: an agent or a shell an extension has the core
//!   hold outside any Run (ADR-0092), recorded across restarts: relaunched,
//!   configured, typed into, forgotten, their declared wait and their
//!   Artefacts live.
//! - **Agent de support**: one interactive agent per Actor, outside any Run,
//!   with the rights of its Actor, opened on a choice of agent and asked
//!   questions while it lives.
//!
//! Hexagonal inside: `domain/` holds the pure rules, `application/` the ports
//! (tmux behind the one [`Tmux`](application::ports::Tmux) port) and one use case
//! per file, `adapters/` the routes and the implementations of the ports. The
//! composition root builds a [`Session`] from the adapters and serves
//! [`router`]. This crate depends on the kernel and the harness context only.

pub mod adapters;
pub mod application;
pub mod domain;
mod wiring;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use application::agent_input::AgentInput;
use application::answer_question::AnswerQuestion;
use application::assistant::{
    AssistantLaunch, CloseAssistant, DeclareFocus, FocusCell, OpenAssistant, SaveFocused,
};
use application::attach::AttachTerminal;
use application::declared_wait::{DeclareWait, LiftWait, TypedInput};
use application::hosted::{Hosted, WithHosted};
use application::native_answer::LiftOnAnswer;
use application::open_shell::OpenShell;
use application::ports::{RunProjects, Tmux};
use application::read_pane::ReadPane;
use application::reply::Reply;
use application::session_ledger::SessionLedger;
use application::shared_terminal::SharedTerminalRegistry;
use application::status::ReadStatus;
use application::support::{Support, SupportLaunch, SupportSources};
use application::sweep::{ReaperGauge, SweepOrphans};
use application::terminal::Terminals;
use application::terminal_text::SendTerminalText;
use application::write_to_node::WriteToNode;

pub use adapters::http::router;
pub use wiring::{SessionOptions, SessionPorts};

/// The context, assembled: its use cases over its ports.
pub struct Session {
    tmux: Arc<dyn Tmux>,
    focus: Arc<FocusCell>,
    ledger: Arc<SessionLedger>,
    options: SessionOptions,
    declare_wait: DeclareWait,
    lift_on_answer: LiftOnAnswer,
    answer_question: AnswerQuestion,
    send_terminal_text: SendTerminalText,
    reply: Reply,
    agent_input: AgentInput,
    write_to_node: Arc<WriteToNode>,
    terminals: Terminals,
    sweep: SweepOrphans,
    read_status: ReadStatus,
    read_pane: ReadPane,
    open_shell: OpenShell,
    attach: AttachTerminal,
    open_assistant: OpenAssistant,
    close_assistant: CloseAssistant,
    declare_focus: DeclareFocus,
    save_focused: SaveFocused,
    hosted: Arc<Hosted>,
    support: Support,
    /// How often the PTY bridge beats a terminal socket, in ms: the
    /// [`TERMINAL_BEAT_INTERVAL`](domain::pty_protocol::TERMINAL_BEAT_INTERVAL),
    /// shortened by tests.
    terminal_beat_ms: AtomicU64,
}

impl Session {
    pub fn new(ports: SessionPorts, options: SessionOptions) -> Arc<Self> {
        let SessionPorts {
            tmux,
            waits,
            panes,
            questions,
            inputs,
            shells,
            owners,
            gauges,
            templates,
            assistant_harness,
            terminal_window,
            extensions,
            projects,
            hosted,
            support,
            events,
            support_skills,
            core_repository,
        } = ports;
        let typed = Arc::new(TypedInput::default());
        let typing = Arc::new(application::agent_input::TypingLocks::default());
        let shared_terminals = Arc::new(SharedTerminalRegistry::default());
        let focus = Arc::new(FocusCell::default());
        let reaper = Arc::new(ReaperGauge::default());
        let ledger = Arc::new(SessionLedger::new(tmux.clone(), extensions.clone()));
        let hosted = Arc::new(
            Hosted::new(
                hosted,
                tmux.clone(),
                extensions.clone(),
                ledger.clone(),
                options.daemon_port,
                options.tmux_cmd_override.clone(),
            )
            .with_typed(typed.clone()),
        );
        // A Session hébergée's Operations are in the Projet of its record.
        let projects: Arc<dyn RunProjects> = Arc::new(WithHosted {
            runs: projects,
            hosted: hosted.registry().clone(),
        });
        let launch = AssistantLaunch {
            repo_root: options.repo_root.clone(),
            daemon_port: options.daemon_port,
            tmux_cmd_override: options.tmux_cmd_override.clone(),
        };
        Arc::new(Self {
            declare_wait: DeclareWait::new(
                waits.clone(),
                tmux.clone(),
                typed.clone(),
                extensions.clone(),
            )
            .with_projects(projects.clone()),
            lift_on_answer: LiftOnAnswer::new(waits.clone(), typed.clone(), extensions.clone())
                .with_projects(projects.clone()),
            answer_question: AnswerQuestion::new(
                waits.clone(),
                questions,
                tmux.clone(),
                extensions.clone(),
            )
            .with_projects(projects.clone()),
            send_terminal_text: SendTerminalText::new(
                waits.clone(),
                tmux.clone(),
                typed.clone(),
                extensions.clone(),
            )
            .with_projects(projects.clone())
            .with_terminals(shared_terminals.clone()),
            reply: Reply::new(
                waits.clone(),
                tmux.clone(),
                typed.clone(),
                extensions.clone(),
            )
            .with_projects(projects.clone())
            .with_terminals(shared_terminals.clone())
            .with_inputs(inputs.clone())
            .with_typing(typing.clone()),
            agent_input: AgentInput::new(
                waits.clone(),
                tmux.clone(),
                typed.clone(),
                extensions.clone(),
            )
            .with_projects(projects.clone())
            .with_terminals(shared_terminals.clone())
            .with_inputs(inputs)
            .with_typing(typing),
            write_to_node: Arc::new(
                WriteToNode::new(
                    waits.clone(),
                    tmux.clone(),
                    extensions.clone(),
                    ledger.clone(),
                )
                .with_typed(typed.clone())
                .with_projects(projects.clone()),
            ),
            terminals: Terminals::new(
                tmux.clone(),
                LiftWait::new(waits, typed, extensions.clone()).with_hosted(hosted.clone()),
                extensions.clone(),
            )
            .with_projects(projects.clone())
            .with_ledger(ledger.clone())
            .with_registry(shared_terminals),
            sweep: SweepOrphans::new(tmux.clone(), owners, focus.clone(), reaper.clone())
                .with_hosted(hosted.registry().clone()),
            read_status: ReadStatus::new(gauges, reaper),
            read_pane: ReadPane::new(panes, tmux.clone(), extensions.clone())
                .with_projects(projects.clone()),
            open_shell: OpenShell::new(
                shells,
                tmux.clone(),
                extensions.clone(),
                options.daemon_port,
            )
            .with_projects(projects.clone())
            .with_ledger(ledger.clone()),
            attach: AttachTerminal::new(tmux.clone(), terminal_window, extensions.clone())
                .with_projects(projects),
            open_assistant: OpenAssistant::new(
                tmux.clone(),
                assistant_harness,
                extensions.clone(),
                launch,
            )
            .with_ledger(ledger.clone()),
            close_assistant: CloseAssistant::new(
                tmux.clone(),
                focus.clone(),
                templates.clone(),
                extensions.clone(),
            ),
            declare_focus: DeclareFocus::new(focus.clone(), templates.clone(), extensions.clone()),
            save_focused: SaveFocused::new(focus.clone(), templates, extensions.clone()),
            support: Support::new(
                tmux.clone(),
                support,
                extensions,
                SupportLaunch {
                    root: options.support_root.clone(),
                    daemon_port: options.daemon_port,
                    tmux_cmd_override: options.tmux_cmd_override.clone(),
                },
            )
            .with_ledger(ledger.clone())
            .with_events(events)
            .with_sources(Arc::new(SupportSources::new(
                support_skills,
                core_repository,
                options.core_source_root.clone(),
                pdo_platform::domain::release_channel::CORE_VERSION,
            ))),
            hosted,
            tmux,
            focus,
            ledger,
            options,
            terminal_beat_ms: AtomicU64::new(
                domain::pty_protocol::TERMINAL_BEAT_INTERVAL.as_millis() as u64,
            ),
        })
    }

    /// How often the PTY bridge beats the terminal sockets it opens.
    pub fn terminal_beat_interval(&self) -> Duration {
        Duration::from_millis(self.terminal_beat_ms.load(Ordering::Relaxed).max(1))
    }

    /// Change the beat of the terminal sockets opened afterwards (test seam).
    pub fn set_terminal_beat_interval(&self, interval: Duration) {
        self.terminal_beat_ms
            .store(interval.as_millis() as u64, Ordering::Relaxed);
    }

    /// tmux, on the daemon's private socket: the one way the rest of PDO
    /// reaches it.
    pub fn tmux(&self) -> &Arc<dyn Tmux> {
        &self.tmux
    }

    pub fn options(&self) -> &SessionOptions {
        &self.options
    }

    /// The declared wait (`pdo wait-user`, and the daemon's own on a refused
    /// completion).
    pub fn declare_wait(&self) -> &DeclareWait {
        &self.declare_wait
    }

    /// The answer to a native question lifts the `declared` wait (CORE-349):
    /// what the harness's hook after the tool reaches.
    pub fn lift_on_answer(&self) -> &LiftOnAnswer {
        &self.lift_on_answer
    }

    /// A card of the Mode Conversation answers a native question (CORE-366).
    pub fn answer_question(&self) -> &AnswerQuestion {
        &self.answer_question
    }

    /// « Copy & send to terminal »: a text into a node's input, no Enter.
    pub fn send_terminal_text(&self) -> &SendTerminalText {
        &self.send_terminal_text
    }

    /// The Réponse from a node's panel (CORE-365): typed and submitted,
    /// spectator included, no take-over.
    pub fn reply(&self) -> &Reply {
        &self.reply
    }

    /// Write and take the agent's input of a node (CORE-488): the Brouillon
    /// of the Mode Chat, across the terminal.
    pub fn agent_input(&self) -> &AgentInput {
        &self.agent_input
    }

    /// Write into a Node that waits for a person, on behalf of an Actor (API
    /// 0.23): what the extensions' `Host::write_to_node` reaches.
    pub fn write_to_node(&self) -> &Arc<WriteToNode> {
        &self.write_to_node
    }

    /// The orphan sweep, at boot and on the reaper interval.
    pub fn sweep(&self) -> &SweepOrphans {
        &self.sweep
    }

    /// The focus of each library assistant.
    pub fn focus(&self) -> &FocusCell {
        &self.focus
    }

    /// The live sessions, as the extensions are told about them: who started
    /// each, who takes control, when it ends (CORE-61).
    pub fn ledger(&self) -> &Arc<SessionLedger> {
        &self.ledger
    }

    /// The terminals the PTY bridge pilots.
    pub fn terminals(&self) -> &Terminals {
        &self.terminals
    }

    pub fn read_status(&self) -> &ReadStatus {
        &self.read_status
    }

    pub fn read_pane(&self) -> &ReadPane {
        &self.read_pane
    }

    pub fn open_shell(&self) -> &OpenShell {
        &self.open_shell
    }

    pub fn attach(&self) -> &AttachTerminal {
        &self.attach
    }

    pub fn open_assistant(&self) -> &OpenAssistant {
        &self.open_assistant
    }

    pub fn close_assistant(&self) -> &CloseAssistant {
        &self.close_assistant
    }

    pub fn declare_focus(&self) -> &DeclareFocus {
        &self.declare_focus
    }

    pub fn save_focused(&self) -> &SaveFocused {
        &self.save_focused
    }

    /// The Sessions hébergées of the extensions (ADR-0092).
    pub fn hosted(&self) -> &Arc<Hosted> {
        &self.hosted
    }

    /// The Agents de support, one per Actor.
    pub fn support(&self) -> &Support {
        &self.support
    }
}
