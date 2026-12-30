//! What the daemon sends right behind the opening of a terminal applies to
//! it: its size, its keystrokes, its close (CORE-727).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use pdo_extension_api::{FrameLink, LinkDown, RunnerFrame};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

use super::super::handle::dispatch;
use super::super::tests::side_over;
use super::super::RunnerSide;
use crate::adapters::embedded::testing::{FakeTmux, LossySink};
use crate::domain::contract::wire::{from_frame, StreamId};
use crate::domain::contract::{FromRunner, RunnerRequest, ToRunner};

const STREAM: StreamId = 7;

/// The link: what the Runner sends the daemon.
struct Sent(Mutex<UnboundedSender<FromRunner>>);

impl FrameLink for Sent {
    fn send(&self, frame: RunnerFrame) -> Result<(), LinkDown> {
        let message = from_frame(frame).expect("a message of the Runner");
        let _ = self.0.lock().unwrap().send(message);
        Ok(())
    }
}

struct Rig {
    side: Arc<RunnerSide>,
    sent: UnboundedReceiver<FromRunner>,
    _dir: tempfile::TempDir,
}

impl Rig {
    /// A Runner whose terminals run `script`.
    fn new(script: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let tmux = Arc::new(FakeTmux::default());
        *tmux.attach.lock().unwrap() = Some(vec!["sh".into(), "-c".into(), script.into()]);
        let side = side_over(dir.path(), tmux, Arc::new(LossySink::default()));
        let (tx, sent) = unbounded_channel();
        side.link.set(Some(Arc::new(Sent(Mutex::new(tx)))));
        Self {
            side,
            sent,
            _dir: dir,
        }
    }

    /// `messages` as the link hands them: one right after the other.
    fn receives(&self, messages: Vec<ToRunner>) {
        for message in messages {
            dispatch(&self.side, message);
        }
    }

    /// What the terminal wrote until it closed.
    async fn until_closed(&mut self) -> String {
        let mut written = Vec::new();
        let closed = tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                match self.sent.recv().await.expect("the link stays open") {
                    FromRunner::TerminalOutput { stream, bytes } => {
                        assert_eq!(stream, STREAM);
                        written.extend(bytes);
                    }
                    FromRunner::TerminalClosed { stream } => {
                        assert_eq!(stream, STREAM);
                        return;
                    }
                    _ => {}
                }
            }
        })
        .await;
        let written = String::from_utf8_lossy(&written).to_string();
        assert!(closed.is_ok(), "the terminal never closed: {written:?}");
        written
    }
}

fn open() -> ToRunner {
    ToRunner::Request {
        id: 1,
        request: Box::new(RunnerRequest::TerminalOpen {
            stream: STREAM,
            session: "pdo-r-n-iter-1".into(),
            cols: 80,
            rows: 24,
        }),
    }
}

#[tokio::test]
async fn a_size_and_keystrokes_right_behind_the_open_reach_the_terminal() {
    let mut rig = Rig::new("read typed; stty size; echo \"got $typed\"");
    let resize = |cols, rows| ToRunner::TerminalResize {
        stream: STREAM,
        cols,
        rows,
    };
    rig.receives(vec![
        open(),
        resize(100, 40),
        resize(58, 13),
        ToRunner::TerminalInput {
            stream: STREAM,
            bytes: b"hello\n".to_vec(),
        },
    ]);
    let written = rig.until_closed().await;
    assert!(written.contains("13 58"), "the last size: {written:?}");
    assert!(written.contains("got hello"), "{written:?}");
}

#[tokio::test]
async fn a_close_right_behind_the_open_detaches_the_terminal() {
    let mut rig = Rig::new("exec cat");
    rig.receives(vec![open(), ToRunner::TerminalClose { stream: STREAM }]);
    rig.until_closed().await;
    assert!(rig.side.terminals.attached().is_empty());
}
