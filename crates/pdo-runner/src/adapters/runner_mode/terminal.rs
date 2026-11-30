//! A browser's terminal on a session of the Runner: `tmux attach` in a
//! pseudo-terminal here, its bytes on the link. The daemon's PTY bridge keeps
//! deciding who pilots and who watches (ADR-0075); this end only attaches.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use tracing::warn;

use super::RunnerSide;
use crate::domain::contract::wire::StreamId;
use crate::domain::contract::FromRunner;

struct Attached {
    writer: Box<dyn Write + Send>,
    master: Box<dyn MasterPty + Send>,
    child: Box<dyn Child + Send + Sync>,
}

/// The terminals attached here, by stream.
#[derive(Default)]
pub(crate) struct Terminals {
    attached: Mutex<HashMap<StreamId, Attached>>,
}

impl Terminals {
    fn attached(&self) -> std::sync::MutexGuard<'_, HashMap<StreamId, Attached>> {
        self.attached.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Attach `session` for `stream`; its output goes on the link until the
    /// attach ends.
    pub(crate) fn open(
        &self,
        side: &Arc<RunnerSide>,
        stream: StreamId,
        session: &str,
        cols: u16,
        rows: u16,
    ) {
        let closed = || {
            side.send(&FromRunner::TerminalClosed { stream });
        };
        let pair = match native_pty_system().openpty(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        }) {
            Ok(pair) => pair,
            Err(e) => {
                warn!("terminal of {session}: no PTY: {e}");
                return closed();
            }
        };
        let argv = side.tmux.attach_argv(session, false);
        let mut cmd = CommandBuilder::new(&argv[0]);
        cmd.args(&argv[1..]);
        cmd.env("TERM", "xterm-256color");
        let (Ok(mut reader), Ok(writer)) =
            (pair.master.try_clone_reader(), pair.master.take_writer())
        else {
            warn!("terminal of {session}: the PTY could not be read or written");
            return closed();
        };
        let child = match pair.slave.spawn_command(cmd) {
            Ok(child) => child,
            Err(e) => {
                warn!("terminal of {session}: tmux attach failed: {e}");
                return closed();
            }
        };
        drop(pair.slave);
        self.attached().insert(
            stream,
            Attached {
                writer,
                master: pair.master,
                child,
            },
        );
        let side = side.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if !side.send(&FromRunner::TerminalOutput {
                            stream,
                            bytes: buf[..n].to_vec(),
                        }) {
                            break;
                        }
                    }
                }
            }
            side.terminals.close(stream);
            side.send(&FromRunner::TerminalClosed { stream });
        });
    }

    pub(crate) fn input(&self, stream: StreamId, bytes: &[u8]) {
        if let Some(attached) = self.attached().get_mut(&stream) {
            let _ = attached.writer.write_all(bytes);
        }
    }

    pub(crate) fn resize(&self, stream: StreamId, cols: u16, rows: u16) {
        if let Some(attached) = self.attached().get(&stream) {
            let _ = attached.master.resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            });
        }
    }

    /// Detach: the `tmux attach` client killed and reaped, the session left
    /// running.
    pub(crate) fn close(&self, stream: StreamId) {
        let removed = self.attached().remove(&stream);
        if let Some(mut attached) = removed {
            std::thread::spawn(move || {
                let _ = attached.child.kill();
                let _ = attached.child.wait();
                drop(attached.writer);
            });
        }
    }

    pub(crate) fn close_all(&self) {
        let streams: Vec<StreamId> = self.attached().keys().copied().collect();
        for stream in streams {
            self.close(stream);
        }
    }
}
