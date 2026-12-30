//! A terminal of a session on a provided Runner, streamed over its link. A
//! terminal opened while its session launches opens once the Runner answered
//! the launch (CORE-526): the session does not exist before, and an attach
//! then would end at once.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use pdo_extension_api::FrameLink;
use pdo_session::application::ports::RemoteTerminal;

use super::RemoteRunner;
use crate::application::sessions::Sessions;
use crate::domain::contract::wire::StreamId;
use crate::domain::contract::{RunnerRequest, ToRunner};

/// How often a terminal opened while its session launches looks whether the
/// launch was answered.
const LAUNCH_POLL: Duration = Duration::from_millis(200);

/// The size of a terminal: the browser's last one. Held while it is sent, by
/// an open as by a resize: a new size never leaves before the open that
/// carries the one it replaces (CORE-727).
type Size = Arc<Mutex<(u16, u16)>>;

impl RemoteRunner {
    /// A terminal on `session`, streamed over the link.
    pub(super) fn open_terminal_stream(
        &self,
        session: &str,
        cols: u16,
        rows: u16,
    ) -> Option<RemoteTerminal> {
        let link = self.link().ok()?;
        let (tx, rx) = tokio::sync::mpsc::channel(256);
        let stream = {
            let mut state = self.state();
            let stream = state.next_stream;
            state.next_stream += 1;
            state.streams.insert(stream, tx);
            stream
        };
        let size: Size = Arc::new(Mutex::new((cols, rows)));
        if self.session_in_launch(session) {
            self.open_once_launched(stream, session.to_string(), size.clone());
        } else {
            self.send_terminal_open(&link, stream, session, &size);
        }
        let (input, resize, close) = (self.me.clone(), self.me.clone(), self.me.clone());
        Some(RemoteTerminal {
            output: rx,
            input: Box::new(move |bytes: &[u8]| {
                input.upgrade().is_some_and(|r| {
                    r.send(&ToRunner::TerminalInput {
                        stream,
                        bytes: bytes.to_vec(),
                    })
                })
            }),
            resize: Box::new(move |cols, rows| {
                let mut size = size.lock().unwrap_or_else(|e| e.into_inner());
                *size = (cols, rows);
                if let Some(r) = resize.upgrade() {
                    r.send(&ToRunner::TerminalResize { stream, cols, rows });
                }
            }),
            close: Box::new(move || {
                if let Some(r) = close.upgrade() {
                    r.state().streams.remove(&stream);
                    r.send(&ToRunner::TerminalClose { stream });
                }
            }),
        })
    }

    /// Open terminal `stream` on `session`, at the browser's last `size`,
    /// once its launch is answered (or its bound passed). A terminal closed
    /// meanwhile opens nothing; one whose link is gone ends. Keystrokes typed
    /// before the open reach no session: there is none yet.
    fn open_once_launched(&self, stream: StreamId, session: String, size: Size) {
        let me = self.me.clone();
        self.wiring.runtime.spawn(async move {
            loop {
                let Some(runner) = me.upgrade() else { return };
                if !runner.state().streams.contains_key(&stream) {
                    return;
                }
                if !runner.session_in_launch(&session) {
                    match runner.link() {
                        Ok(link) => {
                            runner.send_terminal_open(&link, stream, &session, &size);
                            // Closed while it opened: its close went before.
                            if !runner.state().streams.contains_key(&stream) {
                                runner.send(&ToRunner::TerminalClose { stream });
                            }
                        }
                        Err(_) => {
                            runner.state().streams.remove(&stream);
                        }
                    }
                    return;
                }
                drop(runner);
                tokio::time::sleep(LAUNCH_POLL).await;
            }
        });
    }

    /// Ask the Runner to open terminal `stream` on `session` at `size`.
    fn send_terminal_open(
        &self,
        link: &Arc<dyn FrameLink>,
        stream: StreamId,
        session: &str,
        size: &Size,
    ) {
        let size = size.lock().unwrap_or_else(|e| e.into_inner());
        let (cols, rows) = *size;
        self.notify(
            link,
            RunnerRequest::TerminalOpen {
                stream,
                session: session.to_string(),
                cols,
                rows,
            },
        );
    }
}
