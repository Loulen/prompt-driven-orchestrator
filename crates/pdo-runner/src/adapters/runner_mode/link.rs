//! The `pdo runner` end of the link: the frames handed to the main loop, the
//! current link (replaced when opened again), the events onto it.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pdo_extension_api::{FrameLink, FrameSink, RunnerFrame};
use tokio::sync::mpsc::UnboundedSender;
use tracing::{info, warn};

use super::RunnerSide;
use crate::application::transport::EventSink;
use crate::application::Runner;
use crate::domain::contract::wire::to_frame;
use crate::domain::contract::{FromRunner, Sequenced, OLDEST_PROTOCOL};

/// The inbound frames, handed to the main loop.
pub(super) struct Inbound(pub(super) UnboundedSender<Option<RunnerFrame>>);

impl FrameSink for Inbound {
    fn frame(&self, frame: RunnerFrame) {
        let _ = self.0.send(Some(frame));
    }

    fn closed(&self, detail: &str) {
        warn!("the link to the daemon closed: {detail}");
        let _ = self.0.send(None);
    }
}

/// The link to the daemon, replaced when it is opened again, and the version
/// it settled on: every frame sent says it, so a daemon of an older spoken
/// version reads them.
pub(crate) struct CurrentLink {
    link: Mutex<Option<Arc<dyn FrameLink>>>,
    protocol: AtomicU32,
}

impl Default for CurrentLink {
    fn default() -> Self {
        Self {
            link: Mutex::default(),
            protocol: AtomicU32::new(OLDEST_PROTOCOL),
        }
    }
}

impl CurrentLink {
    /// A new link (or none) speaks the oldest version until the daemon's
    /// `Hello` settles one.
    pub(super) fn set(&self, link: Option<Arc<dyn FrameLink>>) {
        *self.link.lock().unwrap_or_else(|e| e.into_inner()) = link;
        self.protocol.store(OLDEST_PROTOCOL, Ordering::SeqCst);
    }

    /// The daemon's `Hello` settled the link on `protocol`.
    pub(crate) fn settle(&self, protocol: u32) {
        self.protocol.store(protocol, Ordering::SeqCst);
    }

    /// The version the link settled on.
    pub(crate) fn protocol(&self) -> u32 {
        self.protocol.load(Ordering::SeqCst)
    }
}

impl FrameLink for CurrentLink {
    fn send(&self, mut frame: RunnerFrame) -> Result<(), pdo_extension_api::LinkDown> {
        let link = self.link.lock().unwrap_or_else(|e| e.into_inner()).clone();
        frame.protocol = self.protocol();
        match link {
            Some(link) => link.send(frame),
            None => Err(pdo_extension_api::LinkDown(
                "not linked to the daemon".into(),
            )),
        }
    }
}

/// The embedded Runner's events, onto the link.
pub(super) struct LinkSink(pub(super) Arc<dyn FrameLink>);

impl EventSink for LinkSink {
    fn send(&self, event: Sequenced) {
        // A reliable event lost here stays in the outbox, sent again.
        let _ = self.0.send(to_frame(&FromRunner::Event(event)));
    }
}

/// Link again after the link closed, until `reconnect` runs out; `false`
/// when it did.
pub(super) async fn reconnect(
    transport: &mut impl FnMut(Arc<dyn FrameSink>) -> Option<Box<dyn FrameLink>>,
    tx: &UnboundedSender<Option<RunnerFrame>>,
    current: &CurrentLink,
    side: &RunnerSide,
) -> bool {
    let deadline = tokio::time::Instant::now() + side.options.reconnect;
    loop {
        if let Some(link) = transport(Arc::new(Inbound(tx.clone()))) {
            current.set(Some(Arc::from(link)));
            info!("pdo runner `{}`: linked again", side.options.name);
            side.forget_live_reports();
            side.embedded.resend_unacknowledged();
            return true;
        }
        if tokio::time::Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_secs(1).min(side.options.reconnect)).await;
    }
}
