//! The far end of a bridged terminal (CORE-388): a local `tmux attach` in a
//! PTY, or the terminal of a session running on another Runner.

use std::io::{Read, Write};
use std::sync::Arc;

use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use tokio::sync::mpsc;
use tracing::{error, warn};

use crate::domain::shared_terminal::INITIAL_SIZE;

/// The far end of a bridged terminal: a local `tmux attach` in a PTY, or the
/// terminal of a session running elsewhere (CORE-388).
pub(super) struct Endpoint {
    /// Keystrokes to the terminal, shared (#946: never owned by the input task).
    pub(super) writer: Arc<std::sync::Mutex<Box<dyn Write + Send>>>,
    /// The browser's terminal changed size.
    pub(super) resize: Box<dyn Fn(u16, u16) + Send>,
    /// Ends when the terminal's output does.
    pub(super) read_handle: tokio::task::JoinHandle<()>,
    /// What the terminal writes.
    pub(super) output: mpsc::Receiver<Vec<u8>>,
    /// Tear the far end down once the connection is over.
    pub(super) teardown: Box<dyn FnOnce() + Send>,
    /// The `tmux attach` client's pid, whose `ignore-size` follows the role;
    /// `None` when the bridge has none to follow (a session elsewhere, or in
    /// launch: that one follows it itself once attached).
    pub(super) client_pid: Option<u32>,
}

/// Keystrokes handed to a remote terminal.
struct RemoteWriter(crate::application::ports::TerminalInput);

impl Write for RemoteWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if (self.0)(buf) {
            Ok(buf.len())
        } else {
            Err(std::io::Error::other("remote terminal gone"))
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Endpoint {
    /// A session running elsewhere: its output, its input, its size.
    pub(super) fn remote(terminal: crate::application::ports::RemoteTerminal) -> Self {
        let crate::application::ports::RemoteTerminal {
            mut output,
            input,
            resize,
            close,
        } = terminal;
        let (tx, rx) = mpsc::channel::<Vec<u8>>(64);
        let read_handle = tokio::spawn(async move {
            while let Some(chunk) = output.recv().await {
                if tx.send(chunk).await.is_err() {
                    break;
                }
            }
        });
        Self {
            writer: Arc::new(std::sync::Mutex::new(Box::new(RemoteWriter(input)))),
            resize: Box::new(resize),
            read_handle,
            output: rx,
            teardown: Box::new(close),
            client_pid: None,
        }
    }

    /// A local `tmux attach` of `argv` in a fresh PTY; `None` when it could
    /// not start (logged).
    pub(super) fn local(argv: &[String], session_id: &str) -> Option<Self> {
        let pty_system = native_pty_system();
        let initial_size = PtySize {
            rows: INITIAL_SIZE.rows,
            cols: INITIAL_SIZE.cols,
            pixel_width: 0,
            pixel_height: 0,
        };
        let pair = match pty_system.openpty(initial_size) {
            Ok(p) => p,
            Err(e) => {
                error!("Failed to open PTY: {e}");
                return None;
            }
        };
        let mut cmd = CommandBuilder::new(&argv[0]);
        cmd.args(&argv[1..]);
        // The consumer at the other end of this PTY is xterm.js in the browser, so
        // declare that terminal type explicitly instead of inheriting the daemon's
        // ambient TERM. A daemon started headless (systemd, container, CI, nohup)
        // has TERM unset or `dumb`, which makes `tmux attach` abort with
        // "open terminal failed: terminal does not support clear" — the inline
        // manager/node terminal then shows that error instead of the session.
        cmd.env("TERM", "xterm-256color");

        // Acquire the master-side reader and writer BEFORE spawning the child.
        // Both are fallible; taking them first means that once the child exists the
        // only path out is the teardown — no early return can drop an unreaped
        // child (#495).
        let mut pty_reader = match pair.master.try_clone_reader() {
            Ok(r) => r,
            Err(e) => {
                error!("Failed to clone PTY reader: {e}");
                return None;
            }
        };
        let pty_writer = match pair.master.take_writer() {
            Ok(w) => w,
            Err(e) => {
                error!("Failed to take PTY writer: {e}");
                return None;
            }
        };
        let mut child = match pair.slave.spawn_command(cmd) {
            Ok(c) => c,
            Err(e) => {
                error!("Failed to spawn tmux attach for {session_id}: {e}");
                return None;
            }
        };
        let client_pid = child.process_id();
        drop(pair.slave);
        let master = pair.master;

        // Channel: PTY stdout → async sender → WebSocket
        let (pty_tx, pty_rx) = mpsc::channel::<Vec<u8>>(64);
        // Blocking read from PTY, send chunks through channel
        let read_handle = tokio::task::spawn_blocking(move || {
            let mut buf = [0u8; 4096];
            loop {
                match pty_reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        if pty_tx.blocking_send(buf[..n].to_vec()).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });
        Some(Self {
            // #946: leaving a terminal writes nothing into it. portable-pty's
            // `Drop for UnixMasterWriter` writes `\n` + VEOF (`^D`) into the master;
            // released while the `tmux attach` client is alive, the client forwards
            // them to the pane (a blank line in Claude Code's prompt on every node
            // switch, a hosted shell killed). So the writer is shared, never owned, by
            // the input task: whatever way that task ends (close, abandoned socket,
            // write error, panic, or still running when another task wins the
            // select!), it only drops a handle. The last one goes after the
            // teardown, when nothing forwards the bytes any more.
            writer: Arc::new(std::sync::Mutex::new(pty_writer)),
            resize: Box::new(move |cols, rows| {
                let new_size = PtySize {
                    rows,
                    cols,
                    pixel_width: 0,
                    pixel_height: 0,
                };
                if let Err(e) = master.resize(new_size) {
                    warn!("PTY resize failed: {e}");
                }
            }),
            read_handle,
            output: pty_rx,
            // Reap the `tmux attach` child (#495). portable_pty's Child, like std's,
            // does NOT wait() on drop, so before this every closed pane leaked a
            // `[tmux: client] <defunct>` for the daemon's whole lifetime. A bare
            // wait() is NOT enough: try_clone_reader()/take_writer() each dup() the
            // master fd, so on a plain socket close the reader task still holds one
            // open, the client has NOT received SIGHUP, and wait() would block
            // forever. kill() signals the client PID directly (SIGHUP, then SIGKILL
            // after a ~250ms grace) regardless of fd state; wait() then reaps it.
            // Killing the client also closes the slave, unblocking the reader task.
            teardown: Box::new(move || {
                let _ = child.kill();
                let _ = child.wait();
            }),
            client_pid,
        })
    }
}
