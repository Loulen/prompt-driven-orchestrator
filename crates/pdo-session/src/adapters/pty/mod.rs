//! PTY bridge (the terminal's driver): spawns `tmux attach -t <session>` inside
//! a pseudo-terminal and bridges byte I/O between the PTY and a WebSocket.
//!
//! Upgrade: `WS /sessions/{id}/pty?poste=<id>`. The optional `poste` names the
//! browser (#867, ADR-0075); a socket without one counts as a poste of its own.
//! An Actor with `session` × `read` but not `session` × `attach` connects
//! read-only: it watches, never drives, and its frames say why.
//!
//! Protocol (WS → daemon):
//! - Binary frames → stdin of the PTY (user keystrokes), dropped while the
//!   connection is a spectator; text takes the session out of copy mode first
//!   (see [`CopyModeExit`])
//! - Text frames with JSON `{"type":"resize","cols":N,"rows":N}` → PTY resize
//! - Text frames with JSON `{"type":"take_control"}` → a spectator takes the hand
//!   (#870); ignored from the pilot or a solo terminal
//! - Text frames with JSON `{"type":"interrupt"}` → the daemon presses the
//!   agent's interrupt key itself (CORE-693); refused to a spectator
//!
//! Protocol (daemon → WS):
//! - Binary frames ← stdout of the PTY (terminal output)
//! - Text frames with JSON `{"type":"role","role":"solo"|"pilot"|"spectator",…}`
//!   on every role change (see [`RoleMsg`](crate::domain::shared_terminal::RoleMsg))
//! - Text frame with JSON `{"type":"interrupted","sent":bool}`: the answer to
//!   an `interrupt`, to the connection that asked, after its role
//! - Every [`terminal_beat_interval`](crate::Session::terminal_beat_interval)
//!   (ADR-0083 §5): a Ping frame, so no reverse proxy drops a terminal whose
//!   agent is silent, then the Text frame [`HEARTBEAT_FRAME`]: the browser
//!   never sees pings, and this beat is how it tells a silent terminal from a
//!   dead connection (half-open TCP, network cut without a close)
//!
//! The client's Close frame is answered before the connection ends (ADR-0083
//! §3); the opening and the closing have their lines in the journal
//! ([`ws_log`](crate::adapters::http::ws_log)).

use std::io::Write;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::ws::{Message, WebSocket};
use futures_util::{SinkExt, StreamExt};
use pdo_kernel::Actor;
use tokio::sync::{mpsc, oneshot};
use tracing::warn;

use crate::adapters::http::ws_log::{self, Closing, NO_STATUS};

use crate::application::terminal::Admission;
use crate::domain::copy_mode::CopyModeExit;
use crate::domain::pty_protocol::{
    decode_resize, interrupted_frame, is_interrupt, is_take_control, HEARTBEAT_FRAME,
};
use crate::domain::shared_terminal::{TermSize, INITIAL_SIZE};
use crate::Session;

mod endpoint;
mod in_launch;
use endpoint::Endpoint;

/// Keystrokes to the PTY through the shared writer (#946). A poisoned lock
/// (a panic mid-write) ends the input loop like a failed write would.
fn write_input(
    writer: &std::sync::Mutex<Box<dyn Write + Send>>,
    data: &[u8],
) -> std::io::Result<()> {
    writer
        .lock()
        .map_err(|_| std::io::Error::other("PTY writer poisoned"))?
        .write_all(data)
}

/// Who connects to which terminal, and how they were let in.
pub(crate) struct Connecting {
    pub session_id: String,
    pub poste: Option<String>,
    pub actor: Actor,
    pub admission: Admission,
}

/// Bridge an upgraded socket to its session until either side closes, with
/// its lines in the journal; `to_upgrade` is the time the upgrade took.
pub(crate) async fn handle_pty_ws(
    socket: WebSocket,
    connecting: Connecting,
    session: Arc<Session>,
    to_upgrade: Duration,
) {
    let path = format!("/sessions/{}/pty", connecting.session_id);
    ws_log::opened(&path, to_upgrade);
    let opened = Instant::now();
    let closing = bridge(socket, connecting, session).await;
    ws_log::closed(&path, closing, opened.elapsed());
}

/// End a socket the daemon cannot bridge with its own Close: a socket left
/// without one reads as a dropped daemon (`1006`), which the interface reopens.
async fn give_up(mut socket: WebSocket) -> Closing {
    let _ = socket.send(Message::Close(None)).await;
    Closing::ByDaemon
}

async fn bridge(socket: WebSocket, connecting: Connecting, session: Arc<Session>) -> Closing {
    let Connecting {
        session_id,
        poste,
        actor,
        admission,
    } = connecting;
    let terminals = session.terminals();

    // #867 / ADR-0075: join the terminal's presence before attaching, so a
    // spectator's client is born with `ignore-size` and never weighs on the
    // window, not even for the instant before a `refresh-client` would land.
    let (role_tx, mut role_rx) = mpsc::unbounded_channel::<String>();
    let answer_tx = role_tx.clone();
    let read_only = matches!(admission, Admission::ReadOnly(_));
    let mut membership = match admission {
        Admission::Drives => terminals
            .registry()
            .join(&session_id, poste, actor.clone(), role_tx),
        Admission::ReadOnly(why) => {
            terminals
                .registry()
                .join_read_only(&session_id, poste, actor.clone(), role_tx, why)
        }
    };
    let conn_id = membership.id;
    let attach_ignoring_size = *membership.ignore_size.borrow_and_update();

    // CORE-388: a session running elsewhere (a node of a Run on a Runner in
    // another process) is piped through its Runner; any other is attached here,
    // pinned to the daemon's private socket so we don't accidentally reach into
    // another pdo daemon's tmux state on the same host, once its session
    // exists when it is still in launch.
    let remote = terminals.open_remote(&session_id, INITIAL_SIZE.cols, INITIAL_SIZE.rows);
    let in_launch = remote.is_none() && terminals.in_launch(&session_id);
    let attaches_later = remote.is_some() || in_launch;
    let endpoint = match remote {
        Some(remote) => Some(Endpoint::remote(remote)),
        None if in_launch => Some(Endpoint::once_launched(
            session.clone(),
            session_id.clone(),
            membership.ignore_size.clone(),
        )),
        None => Endpoint::local(
            &terminals.attach_argv(&session_id, attach_ignoring_size),
            &session_id,
        ),
    };
    let Some(Endpoint {
        writer: pty_writer,
        resize,
        read_handle,
        output: mut pty_rx,
        teardown,
        client_pid,
    }) = endpoint
    else {
        terminals.registry().leave(&session_id, conn_id);
        return give_up(socket).await;
    };

    // Role changes after the attach flip the client's `ignore-size` live. The
    // task ends on its own when the connection leaves the registry.
    let flags_handle = client_pid
        .map(|pid| tokio::spawn(terminals.follow_ignore_size(pid, membership.ignore_size.clone())));
    let spectator = membership.spectator.clone();

    // CORE-61: the first to drive the terminal took control of it, once its
    // attach runs. A local `tmux attach` runs now. A remote one, or one whose
    // session is in launch, runs once its session exists (CORE-526: it
    // attaches then, or never): announced at its first output, if the
    // connection still drives then.
    if membership.took_the_hand && !attaches_later {
        terminals.joined_as_driver(&actor, &session_id).await;
    }
    let mut announce = (membership.took_the_hand && attaches_later).then(|| {
        let (session, actor, session_id, spectator) = (
            session.clone(),
            actor.clone(),
            session_id.clone(),
            spectator.clone(),
        );
        move || {
            if spectator.load(std::sync::atomic::Ordering::SeqCst) {
                return;
            }
            tokio::spawn(async move {
                session
                    .terminals()
                    .joined_as_driver(&actor, &session_id)
                    .await;
            });
        }
    });

    let (mut ws_sink, mut ws_stream) = socket.split();
    let input_writer = Arc::clone(&pty_writer);

    // The input task tells the output task that the client sent its Close:
    // the answer goes out through the sink, which the output task owns.
    let (client_closed_tx, mut client_closed_rx) = oneshot::channel::<()>();

    // Task 2: forward PTY output and role frames to the WebSocket, and beat it
    // (ADR-0083 §5): an agent that thinks for minutes leaves the socket silent,
    // and a reverse proxy closes a silent WebSocket once its read timeout runs
    // out. The browser answers the Ping on its own but cannot see it: the
    // heartbeat Text frame is what its silence delay reads.
    let beat_every = session.terminal_beat_interval();
    let ws_send_handle = tokio::spawn(async move {
        let mut beat =
            tokio::time::interval_at(tokio::time::Instant::now() + beat_every, beat_every);
        loop {
            let msg = tokio::select! {
                data = pty_rx.recv() => match data {
                    Some(data) => {
                        if let Some(announce) = announce.take() {
                            announce();
                        }
                        Message::Binary(data.into())
                    }
                    None => break,
                },
                Some(frame) = role_rx.recv() => Message::Text(frame.into()),
                _ = beat.tick() => {
                    if ws_sink.send(Message::Ping(Vec::new().into())).await.is_err() {
                        return Closing::Dropped;
                    }
                    Message::Text(HEARTBEAT_FRAME.into())
                }
                _ = &mut client_closed_rx => break,
            };
            if ws_sink.send(msg).await.is_err() {
                return Closing::Dropped;
            }
        }
        // Answers the client's Close when it sent one (queued by the
        // protocol), sends the daemon's own otherwise.
        let _ = ws_sink.close().await;
        Closing::ByDaemon
    });

    // Task 3: read from WebSocket, write to PTY stdin (+ handle resize)
    let input_session = session_id.clone();
    let input_context = session.clone();
    let resize_endpoint = resize;
    let ws_recv_handle = tokio::spawn(async move {
        let terminals = input_context.terminals();
        let mut closing = Closing::Dropped;
        let mut copy_mode = CopyModeExit::default();
        while let Some(Ok(msg)) = ws_stream.next().await {
            match msg {
                // ADR-0075 §3: a spectator is read-only. Its keystrokes (and the
                // mouse reports that travel the same way) never reach the pane,
                // and so never lift a declared wait either.
                Message::Binary(_) if spectator.load(std::sync::atomic::Ordering::SeqCst) => {}
                Message::Binary(data) => {
                    // CORE-693: scrolled up, tmux reads text as commands. Awaited,
                    // so the text comes after the pane is back to its end.
                    if copy_mode.due_before(&data, Instant::now()) {
                        terminals.leave_copy_mode(&input_session).await;
                    }
                    if write_input(&input_writer, &data).is_err() {
                        break;
                    }
                    // #588 / ADR-0069 §1: a human keystroke crossing the bridge is
                    // the observable that lifts a declared wait — an Enter after at
                    // least one typed byte since the declaration. Written to the
                    // PTY first (above), then read: the bridge never delays input.
                    terminals.note_input(&actor, &input_session, &data).await;
                    // An Agent de support's clock starts over on its
                    // person's keystroke.
                    input_context.support().note_input(&input_session, &data);
                }
                Message::Text(text) => {
                    if let Some(resize) = decode_resize(&text) {
                        (resize_endpoint)(resize.cols, resize.rows);
                        terminals.registry().resize(
                            &input_session,
                            conn_id,
                            TermSize {
                                cols: resize.cols,
                                rows: resize.rows,
                            },
                        );
                    } else if is_take_control(&text) {
                        // #870 / ADR-0075: only a spectator's request does
                        // anything; the registry flips the roles, the `ignore-size`
                        // of both postes' clients and the read-only filter. A
                        // read-only connection never takes the hand: not even asked.
                        if read_only {
                            continue;
                        }
                        terminals
                            .take_control(&actor, &input_session, conn_id)
                            .await;
                    } else if is_interrupt(&text) {
                        // A spectator's never reaches the pane, as its keys.
                        let sent = !spectator.load(std::sync::atomic::Ordering::SeqCst)
                            && terminals.interrupt(&input_session).await;
                        let _ = answer_tx.send(interrupted_frame(sent));
                    } else {
                        // Unknown / malformed control frames must NEVER be
                        // written to the PTY as user input — that would inject
                        // stray characters into whatever has the focus inside
                        // tmux (Claude Code's prompt, an editor, etc.). User
                        // keystrokes always travel as Binary frames; Text
                        // frames are reserved for our JSON control protocol.
                        warn!(
                            "Ignoring unrecognized text frame on PTY socket \
                             ({} bytes)",
                            text.len()
                        );
                    }
                }
                Message::Close(frame) => {
                    closing = Closing::ByClient(frame.map_or(NO_STATUS, |f| f.code));
                    let _ = client_closed_tx.send(());
                    break;
                }
                _ => {}
            }
        }
        closing
    });

    // Wait for any task to finish, then clean up
    // The client's Close first: it also ends the output task at once.
    let closing = tokio::select! {
        biased;
        closing = ws_recv_handle => closing.unwrap_or(Closing::Dropped),
        closing = ws_send_handle => closing.unwrap_or(Closing::Dropped),
        _ = read_handle => Closing::ByDaemon,
    };

    // Leave before the reap: the hand passes on (and the remaining clients'
    // `ignore-size` flips) while this client is still being torn down.
    terminals.registry().leave(&session_id, conn_id);
    if let Some(handle) = flags_handle {
        handle.abort();
    }

    // Tear the far end down (the local `tmux attach` reaped, the remote one
    // detached), on a blocking thread so a grace period can't stall the
    // async runtime.
    let _ = tokio::task::spawn_blocking(teardown).await;

    // #946: only now, with the client reaped, may the writer's `\n^D` fire:
    // it lands on a PTY nobody reads. A still-running input task holds the
    // other handle and releases it just as harmlessly when its socket ends.
    drop(pty_writer);

    closing
}
