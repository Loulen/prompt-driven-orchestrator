//! What the Runner sends the daemon: replies, events, agent calls, terminal
//! output; and the closing of the link.

use std::sync::atomic::Ordering;
use std::sync::Weak;
use std::time::Instant;

use pdo_extension_api::{FrameSink, RunnerFrame};
use tracing::{debug, info, warn};

use super::{Answered, RemoteRunner};
use crate::application::registry::Declaration;
use crate::application::RunnerUnreachable;
use crate::domain::contract::wire::from_frame;
use crate::domain::contract::{FromRunner, Reply, RunnerEvent, Sequenced, ToRunner};
use crate::domain::folder_relay::RelayedFolder;

impl RemoteRunner {
    /// What the Runner sent.
    pub(super) fn on_frame(&self, frame: RunnerFrame) {
        // It speaks: an opening of a port stream waits on it in full again.
        self.heard.fetch_add(1, Ordering::SeqCst);
        let message: FromRunner = match from_frame(frame) {
            Ok(m) => m,
            Err(e) => {
                warn!("runner `{}`: {e}", self.name);
                return;
            }
        };
        match message {
            FromRunner::Reply { id, reply } => {
                let pending = self.state().pending.remove(&id);
                if let Some(pending) = pending {
                    pending.answer(Ok(reply));
                }
            }
            FromRunner::Event(event) => self.on_event(event),
            FromRunner::AgentCall(call) => {
                let api = self.wiring.api.clone();
                let me = self.me.clone();
                self.wiring.runtime.spawn(async move {
                    let reply = api.call(call).await;
                    if let Some(me) = me.upgrade() {
                        me.send(&ToRunner::AgentReply(reply));
                    }
                });
            }
            FromRunner::TerminalOutput { stream, bytes } => {
                let tx = self.state().streams.get(&stream).cloned();
                if let Some(tx) = tx {
                    if tx.try_send(bytes).is_err() {
                        debug!("runner `{}`: terminal stream {stream} lagging", self.name);
                    }
                }
            }
            FromRunner::TerminalClosed { stream } => {
                self.state().streams.remove(&stream);
            }
            FromRunner::Port(frame) => self.on_port_frame(frame),
            FromRunner::Draining { turn_delay_ms } => {
                warn!(
                    "runner `{}` got its stop signal: draining it ({}s for a node at work)",
                    self.name,
                    turn_delay_ms / 1000
                );
                let delay = std::time::Duration::from_millis(turn_delay_ms);
                let _ = self.wiring.drains.send((self.id.clone(), delay));
            }
            FromRunner::TranscriptDelta(delta) => match self.mirror_transcript_delta(&delta) {
                Ok(Some(length)) => {
                    self.send(&ToRunner::TranscriptLength(length));
                }
                Ok(None) => {}
                Err(e) => warn!(
                    "runner `{}`: {}: transcript delta left out: {e:#}",
                    self.name, delta.key
                ),
            },
        }
    }

    fn on_event(&self, mut event: Sequenced) {
        // Its causes name the Runner as its provider does, not as it named
        // itself (CORE-405).
        if let RunnerEvent::SessionEnded { reason, .. } | RunnerEvent::LaunchFailed { reason, .. } =
            &mut event.event
        {
            *reason = self.as_shown(reason);
        }
        match &event.event {
            RunnerEvent::Heartbeat => self.state().probes.beat(Instant::now()),
            RunnerEvent::SessionsProbe { sessions, host } => {
                self.state()
                    .probes
                    .report(sessions.clone(), host.clone(), Instant::now());
            }
            RunnerEvent::LiveArtifacts {
                key,
                files,
                removed,
            } => self.mirror_folder(key, RelayedFolder::Live, files, removed),
            RunnerEvent::OutputsChanged {
                key,
                files,
                removed,
            } => self.mirror_folder(key, RelayedFolder::Outputs, files, removed),
            RunnerEvent::DiskReport(report) => {
                self.state().disk =
                    Some((report.clone(), pdo_kernel::clock::now_iso(), Instant::now()));
            }
            RunnerEvent::HarnessVersions { harnesses } => {
                debug!("runner `{}`: harness versions {harnesses:?}", self.name);
                let mut state = self.state();
                state.harnesses = Some(harnesses.clone());
                state.harnesses_heard = state.generation;
            }
            RunnerEvent::TerminalOutput { .. }
            | RunnerEvent::TokenUsage { .. }
            | RunnerEvent::SessionState { .. } => {
                debug!("runner `{}`: {}", self.name, event.event.kind());
            }
            _ if event.event.key().is_some() => {
                let _ = self.wiring.events.send(event);
            }
            _ => debug!("runner `{}`: {} ignored", self.name, event.event.kind()),
        }
    }

    /// Hand the sessions the Runner declared to the decision side; nothing
    /// when it declared none, unless `always` (revision 6: the decision side
    /// tells it then the Runs it entrusts, ADR-0136).
    pub(super) fn hand_declared(
        &self,
        sessions: Vec<crate::domain::contract::DeclaredSession>,
        always: bool,
    ) {
        if sessions.is_empty() && !always {
            return;
        }
        let Some(me) = self.me.upgrade() else {
            return;
        };
        if !sessions.is_empty() {
            info!(
                "runner `{}` declares {} live session(s)",
                self.name,
                sessions.len()
            );
        }
        let _ = self.wiring.declared.send(Declaration {
            runner: self.id.clone(),
            sessions,
            on: me,
        });
    }

    /// The link closed: every reply awaited fails, every terminal ends.
    pub(super) fn on_closed(&self, generation: u64, detail: &str) {
        let pending = {
            let mut state = self.state();
            state.closed_generation = state.closed_generation.max(generation);
            if state.generation != generation {
                return;
            }
            state.link = None;
            state.streams.clear();
            std::mem::take(&mut state.pending)
        };
        self.close_port_streams();
        warn!("runner link to `{}` closed: {detail}", self.name);
        for (_, pending) in pending {
            pending.answer(Err(RunnerUnreachable(format!(
                "the link to the Runner closed: {detail}"
            ))));
        }
    }
}

/// A reply's value, or its error.
pub(super) fn answer(reply: Answered) -> anyhow::Result<serde_json::Value> {
    match reply? {
        Reply::Ok { value } => Ok(value),
        Reply::Err { message } => Err(anyhow::anyhow!(message)),
    }
}

/// What the extension hands the daemon from the Runner.
pub(super) struct Inbound {
    pub(super) runner: Weak<RemoteRunner>,
    pub(super) generation: u64,
}

impl FrameSink for Inbound {
    fn frame(&self, frame: RunnerFrame) {
        if let Some(runner) = self.runner.upgrade() {
            runner.on_frame(frame);
        }
    }

    fn closed(&self, detail: &str) {
        if let Some(runner) = self.runner.upgrade() {
            runner.on_closed(self.generation, detail);
        }
    }
}
