//! How the daemon's end talks over the link: every message becomes a frame
//! of the version the link settled on, checked against what a link carries
//! (ADR-0114 §29), and a request waits for its reply.

use std::sync::Arc;
use std::time::Duration;

use anyhow::anyhow;
use pdo_extension_api::FrameLink;
use tracing::warn;

use super::inbound::answer;
use super::off_workers::off_the_workers;
use super::{Pending, RemoteRunner};
use crate::application::RunnerUnreachable;
use crate::domain::contract::wire::{check_frame, to_frame_in, FrameTooLarge, RequestId};
use crate::domain::contract::{AgentReply, RunnerRequest, ToRunner};

impl RemoteRunner {
    /// `message` as a frame of the version the link settled on, refused when
    /// larger than a link carries: sent, it would break the link of every Run
    /// on the Runner (ADR-0114 §29).
    fn frame(&self, message: &ToRunner) -> Result<pdo_extension_api::RunnerFrame, FrameTooLarge> {
        let frame = to_frame_in(self.state().protocol, message);
        check_frame(&frame)?;
        Ok(frame)
    }

    /// `frame(message)` sent on `link`: refused unsent when too large.
    pub(super) fn send_on(
        &self,
        link: &Arc<dyn FrameLink>,
        message: &ToRunner,
    ) -> anyhow::Result<()> {
        let frame = self.frame(message).map_err(|e| {
            warn!("runner `{}`: {e}", self.name);
            anyhow::Error::new(e)
        })?;
        // A link that cannot send is down.
        link.send(frame)
            .map_err(|e| RunnerUnreachable(e.to_string()))?;
        Ok(())
    }

    /// The version `link` settled on, read with it under one lock; `None`
    /// once another link replaced it.
    pub(super) fn protocol_of(&self, link: &Arc<dyn FrameLink>) -> Option<u32> {
        let state = self.state();
        let current = state.link.as_ref().is_some_and(|l| Arc::ptr_eq(l, link));
        current.then_some(state.protocol)
    }

    /// Send a request without waiting for its reply.
    pub(super) fn notify(&self, link: &Arc<dyn FrameLink>, request: RunnerRequest) {
        let id = self.next_id();
        let _ = self.send_on(
            link,
            &ToRunner::Request {
                id,
                request: Box::new(request),
            },
        );
    }

    fn next_id(&self) -> RequestId {
        let mut state = self.state();
        let id = state.next_id;
        state.next_id += 1;
        id
    }

    /// One request on `link`, waited for on this thread, off the runtime's
    /// workers ([`off_the_workers`]).
    pub(super) fn exchange_on(
        &self,
        link: &Arc<dyn FrameLink>,
        request: RunnerRequest,
        timeout: Duration,
    ) -> anyhow::Result<serde_json::Value> {
        off_the_workers(|| self.exchange_blocking(link, request, timeout))
    }

    fn exchange_blocking(
        &self,
        link: &Arc<dyn FrameLink>,
        request: RunnerRequest,
        timeout: Duration,
    ) -> anyhow::Result<serde_json::Value> {
        let id = self.next_id();
        let (tx, rx) = std::sync::mpsc::channel();
        self.state().pending.insert(id, Pending::Blocking(tx));
        let message = ToRunner::Request {
            id,
            request: Box::new(request),
        };
        if let Err(e) = self.send_on(link, &message) {
            self.state().pending.remove(&id);
            return Err(e);
        }
        let reply = rx.recv_timeout(timeout);
        self.state().pending.remove(&id);
        match reply {
            Ok(reply) => answer(reply),
            Err(_) => Err(self.silent_for(timeout).into()),
        }
    }

    /// No reply came within `timeout`.
    fn silent_for(&self, timeout: Duration) -> RunnerUnreachable {
        RunnerUnreachable(format!(
            "the Runner `{}` did not answer within {}s",
            self.name,
            timeout.as_secs()
        ))
    }

    /// One request, waited for on this thread.
    pub(super) fn request(
        &self,
        request: RunnerRequest,
        timeout: Duration,
    ) -> anyhow::Result<serde_json::Value> {
        let link = self.link()?;
        self.exchange_on(&link, request, timeout)
    }

    /// One request, awaited.
    pub(super) async fn request_async(
        &self,
        request: RunnerRequest,
        timeout: Duration,
    ) -> anyhow::Result<serde_json::Value> {
        let me = self.me.upgrade().ok_or_else(|| anyhow!("runner gone"))?;
        let link = tokio::task::spawn_blocking(move || me.link()).await??;
        let id = self.next_id();
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.state().pending.insert(id, Pending::Async(tx));
        let message = ToRunner::Request {
            id,
            request: Box::new(request),
        };
        if let Err(e) = self.send_on(&link, &message) {
            self.state().pending.remove(&id);
            return Err(e);
        }
        let reply = tokio::time::timeout(timeout, rx).await;
        self.state().pending.remove(&id);
        match reply {
            Ok(Ok(reply)) => answer(reply),
            Ok(Err(_)) => Err(RunnerUnreachable(format!(
                "the link to the Runner `{}` closed",
                self.name
            ))
            .into()),
            Err(_) => Err(self.silent_for(timeout).into()),
        }
    }

    /// Send one message on the open link, best-effort. An agent's reply too
    /// large for a frame becomes an error reply, so the agent's call ends.
    pub(super) fn send(&self, message: &ToRunner) -> bool {
        let link = self.state().link.clone();
        let Some(link) = link else {
            return false;
        };
        match self.send_on(&link, message) {
            Ok(()) => true,
            Err(e) => match e.downcast::<FrameTooLarge>() {
                // Refused before the link: the link itself is fine.
                Ok(too_large) => match message {
                    ToRunner::AgentReply(reply) => {
                        self.send(&ToRunner::AgentReply(too_large_reply(reply.id, &too_large)))
                    }
                    _ => false,
                },
                Err(_) => {
                    // A link that cannot send is down: the next command opens another.
                    let dropped = {
                        let mut state = self.state();
                        let current = state.link.as_ref().is_some_and(|l| Arc::ptr_eq(l, &link));
                        if current {
                            state.link = None;
                        }
                        current
                    };
                    // Its port streams went with it.
                    if dropped {
                        self.close_port_streams();
                    }
                    false
                }
            },
        }
    }
}

/// What the agent reads when the daemon's reply to its call cannot cross the
/// link (ADR-0114 §29): a 502 naming both sizes.
fn too_large_reply(id: u64, too_large: &FrameTooLarge) -> AgentReply {
    AgentReply {
        id,
        status: 502,
        headers: vec![("content-type".into(), "text/plain".into())],
        body: format!("the daemon's reply could not reach the Runner: {too_large}").into_bytes(),
    }
}
