//! A terminal of a session on a provided Runner, streamed over its link.

use pdo_session::application::ports::RemoteTerminal;

use super::RemoteRunner;
use crate::domain::contract::{RunnerRequest, ToRunner};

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
        self.notify(
            &link,
            RunnerRequest::TerminalOpen {
                stream,
                session: session.to_string(),
                cols,
                rows,
            },
        );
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
}
