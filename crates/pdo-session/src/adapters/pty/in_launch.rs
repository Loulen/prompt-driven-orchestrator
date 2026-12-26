//! The far end of a terminal opened while its session is *en lancement* on
//! this daemon's tmux (CORE-690): the session may not exist yet, and a `tmux
//! attach` now would end at once. The terminal stays open, silent, and
//! attaches once the launch answered, as one on a provided Runner does.

use std::io::Write;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use tokio::sync::{mpsc, watch};

use super::endpoint::Endpoint;
use super::write_input;
use crate::domain::shared_terminal::INITIAL_SIZE;
use crate::Session;

/// How often the terminal looks whether the launch answered.
const LAUNCH_POLL: Duration = Duration::from_millis(100);

type Writer = Arc<Mutex<Box<dyn Write + Send>>>;

/// The local attach, once it runs.
struct Attached {
    writer: Writer,
    resize: Box<dyn Fn(u16, u16) + Send>,
    teardown: Box<dyn FnOnce() + Send>,
}

/// What the browser did of the terminal so far, and its attach.
struct State {
    /// The browser's last size.
    size: (u16, u16),
    attached: Option<Attached>,
    /// The browser left: nothing attaches any more.
    left: bool,
}

#[derive(Clone)]
struct Pending(Arc<Mutex<State>>);

impl Pending {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn resize(&self, cols: u16, rows: u16) {
        let mut state = self.state();
        state.size = (cols, rows);
        if let Some(attached) = &state.attached {
            (attached.resize)(cols, rows);
        }
    }

    /// The attach runs, at the browser's last size. Given back when the
    /// browser left meanwhile: the caller tears it down.
    fn attach(&self, attached: Attached) -> Result<(), Attached> {
        let mut state = self.state();
        if state.left {
            return Err(attached);
        }
        let (cols, rows) = state.size;
        (attached.resize)(cols, rows);
        state.attached = Some(attached);
        Ok(())
    }

    /// The browser left.
    fn leave(&self) {
        let attached = {
            let mut state = self.state();
            state.left = true;
            state.attached.take()
        };
        if let Some(attached) = attached {
            tear_down(attached);
        }
    }
}

/// Reap the client, and only then release its writer (#946: dropped earlier,
/// it would write into the pane).
fn tear_down(attached: Attached) {
    let Attached {
        writer, teardown, ..
    } = attached;
    teardown();
    drop(writer);
}

/// Keystrokes to the attach; those typed before it runs reach no session:
/// there is none yet.
struct PendingWriter(Pending);

impl Write for PendingWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        // Written with the state released: a pane that reads nothing must not
        // keep the browser from leaving.
        let writer = self.0.state().attached.as_ref().map(|a| a.writer.clone());
        if let Some(writer) = writer {
            write_input(&writer, buf)?;
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Endpoint {
    /// The local terminal of `session_id`, attached once its launch answered.
    /// Its client's `ignore-size` is the one `ignore_size` wants then, and
    /// follows it. A launch that left no session ends it, as any attach to an
    /// absent session.
    pub(super) fn once_launched(
        session: Arc<Session>,
        session_id: String,
        ignore_size: watch::Receiver<bool>,
    ) -> Self {
        let pending = Pending(Arc::new(Mutex::new(State {
            size: (INITIAL_SIZE.cols, INITIAL_SIZE.rows),
            attached: None,
            left: false,
        })));
        let (tx, output) = mpsc::channel::<Vec<u8>>(64);
        let read_handle = tokio::spawn(attach_once_launched(
            pending.clone(),
            session,
            session_id,
            ignore_size,
            tx,
        ));
        let (resized, left) = (pending.clone(), pending.clone());
        Self {
            writer: Arc::new(Mutex::new(Box::new(PendingWriter(pending)))),
            resize: Box::new(move |cols, rows| resized.resize(cols, rows)),
            read_handle,
            output,
            teardown: Box::new(move || left.leave()),
            client_pid: None,
        }
    }
}

/// Wait for the launch's answer, attach, then pipe what the terminal writes to
/// `tx` until it ends.
async fn attach_once_launched(
    pending: Pending,
    session: Arc<Session>,
    session_id: String,
    mut ignore_size: watch::Receiver<bool>,
    tx: mpsc::Sender<Vec<u8>>,
) {
    let terminals = session.terminals();
    while terminals.in_launch(&session_id) {
        if pending.state().left {
            return;
        }
        tokio::time::sleep(LAUNCH_POLL).await;
    }
    if pending.state().left {
        return;
    }
    let ignoring_size = *ignore_size.borrow_and_update();
    let argv = terminals.attach_argv(&session_id, ignoring_size);
    let Some(Endpoint {
        writer,
        resize,
        read_handle: _,
        output: mut drawn,
        teardown,
        client_pid,
    }) = Endpoint::local(&argv, &session_id)
    else {
        return;
    };
    if let Err(attached) = pending.attach(Attached {
        writer,
        resize,
        teardown,
    }) {
        let _ = tokio::task::spawn_blocking(move || tear_down(attached)).await;
        return;
    }
    // Ends on its own when the connection leaves the registry.
    if let Some(pid) = client_pid {
        tokio::spawn(terminals.follow_ignore_size(pid, ignore_size));
    }
    while let Some(chunk) = drawn.recv().await {
        if tx.send(chunk).await.is_err() {
            break;
        }
    }
}
