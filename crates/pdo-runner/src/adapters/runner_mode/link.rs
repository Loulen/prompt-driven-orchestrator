//! The `pdo runner` end of the link: the frames handed to the main loop, the
//! current link (replaced when opened again), the events onto it.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pdo_extension_api::{FrameLink, FrameSink, RunnerFrame};
use tokio::sync::mpsc::UnboundedSender;
use tracing::{error, info, warn};

use super::RunnerSide;
use crate::application::transport::EventSink;
use crate::application::Runner;
use crate::domain::contract::wire::{check_frame, to_frame};
use crate::domain::contract::{FromRunner, Reply, Sequenced, OLDEST_PROTOCOL};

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
    /// The revision the link settled on, 0 until the daemon's `Hello`.
    revision: AtomicU32,
}

impl Default for CurrentLink {
    fn default() -> Self {
        Self {
            link: Mutex::default(),
            protocol: AtomicU32::new(OLDEST_PROTOCOL),
            revision: AtomicU32::new(0),
        }
    }
}

impl CurrentLink {
    /// A new link (or none) speaks the oldest version until the daemon's
    /// `Hello` settles one.
    pub(super) fn set(&self, link: Option<Arc<dyn FrameLink>>) {
        *self.link.lock().unwrap_or_else(|e| e.into_inner()) = link;
        self.protocol.store(OLDEST_PROTOCOL, Ordering::SeqCst);
        self.revision.store(0, Ordering::SeqCst);
    }

    /// The daemon's `Hello` settled the link on `protocol`.
    pub(crate) fn settle(&self, protocol: u32, revision: u32) {
        self.protocol.store(protocol, Ordering::SeqCst);
        self.revision.store(revision, Ordering::SeqCst);
    }

    /// The revision the link settled on (0 before the daemon's `Hello`).
    pub(crate) fn revision(&self) -> u32 {
        self.revision.load(Ordering::SeqCst)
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
        // A frame past what the link carries would break it, for every Run of
        // this Runner; a reliable event, sent again at each opening, would
        // break it again and again. Refused here, said loud.
        if let Err(too_large) = check_frame(&frame) {
            error!("not sent to the daemon: {too_large}");
            return Err(pdo_extension_api::LinkDown(too_large.to_string()));
        }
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
            side.forget_folder_reports();
            side.embedded.resend_unacknowledged();
            return true;
        }
        if tokio::time::Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_secs(1).min(side.options.reconnect)).await;
    }
}

/// The answer to the daemon's `Hello`: the version and revision both sides
/// speak, the Runner's name, the sessions a previous process left that it
/// stopped (ADR-0133), and the versions of its harnesses. The link settles
/// on them.
pub(super) fn welcome(side: &RunnerSide, hello: &crate::domain::contract::Hello) -> Reply {
    use crate::domain::contract::{
        negotiate, negotiate_revision, Welcome, LAST_DELTA_REVISION, PROTOCOL_REVISION,
        SESSIONS_DECLARED_REVISION, SPOKEN_PROTOCOLS, TRANSCRIPT_RELAY_REVISION,
    };
    match negotiate(hello, SPOKEN_PROTOCOLS) {
        Ok(protocol) => {
            // The Welcome already goes in that version.
            let revision = negotiate_revision(hello, PROTOCOL_REVISION);
            side.link.settle(protocol, revision);
            side.transcripts
                .enable(revision >= TRANSCRIPT_RELAY_REVISION);
            side.transcripts
                .enable_last(revision >= LAST_DELTA_REVISION);
            // What still runs here, for a daemon that presumed this Runner
            // lost: it reattaches or stops each one (CORE-502).
            let sessions = if revision >= SESSIONS_DECLARED_REVISION {
                side.embedded.declare_sessions()
            } else {
                Vec::new()
            };
            Reply::ok(Welcome {
                protocol,
                runner: side.options.name.clone(),
                revision,
                inherited_sessions_stopped: side.inherited_sessions_stopped,
                instance: Some(side.instance.clone()),
                sessions,
                harnesses: side.welcome_harnesses(revision),
            })
        }
        Err(mismatch) => Reply::err(mismatch),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use pdo_extension_api::LinkDown;

    use super::*;
    use crate::domain::contract::wire::MAX_FRAME_BYTES;

    #[derive(Default)]
    struct Counting(AtomicUsize);

    impl FrameLink for Counting {
        fn send(&self, _frame: RunnerFrame) -> Result<(), LinkDown> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    fn frame_of(len: usize) -> RunnerFrame {
        RunnerFrame {
            protocol: OLDEST_PROTOCOL,
            body: serde_json::Value::String("x".repeat(len)),
        }
    }

    #[test]
    fn a_frame_past_what_the_link_carries_is_refused_and_the_link_kept() {
        let wire = Arc::new(Counting::default());
        let current = CurrentLink::default();
        current.set(Some(wire.clone() as Arc<dyn FrameLink>));

        let refused = current.send(frame_of(MAX_FRAME_BYTES as usize + 1));
        assert!(refused.is_err_and(|e| e.0.contains("not sent")));
        assert_eq!(wire.0.load(Ordering::SeqCst), 0, "nothing reached the link");

        current.send(frame_of(1024)).unwrap();
        assert_eq!(
            wire.0.load(Ordering::SeqCst),
            1,
            "the link still carries the others"
        );
    }
}
