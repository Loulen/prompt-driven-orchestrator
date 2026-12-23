//! What one look at a live node decides, from what its session, its harness and its log say.
//!
//! The clock of the tests is the one of the journals: event `n` happens at minute `n`.

use std::cell::RefCell;
use std::time::{Duration, SystemTime};

use pdo_harness::registry::{CLAUDE, COPILOT, OPENCODE};

use super::detector::*;
use crate::domain::event::Event;
use crate::domain::journal;

mod death;
mod reads;
mod turn;

/// `seconds` after event `event` of a journal.
fn after(event: usize, seconds: f64) -> SystemTime {
    let at = chrono::DateTime::parse_from_rfc3339(&journal::at(event)).unwrap();
    let moment = Duration::from_secs_f64(seconds.abs());
    if seconds < 0.0 {
        SystemTime::from(at) - moment
    } else {
        SystemTime::from(at) + moment
    }
}

/// The node `work#1` as its machine shows it, and what was looked at.
#[derive(Default)]
struct Probes {
    dead: bool,
    closed_at: Option<SystemTime>,
    transcript: Option<TranscriptTail>,
    outputs: bool,
    pane: &'static str,
    looked_at: RefCell<Vec<&'static str>>,
}

impl Probes {
    fn look(&self, what: &'static str) {
        self.looked_at.borrow_mut().push(what);
    }
}

impl NodeProbes for Probes {
    fn session_alive(&self) -> bool {
        self.look("session");
        !self.dead
    }
    fn transcript_tail(&self) -> Option<TranscriptTail> {
        self.look("transcript");
        self.transcript.clone()
    }
    fn outputs_valid(&self) -> bool {
        self.look("outputs");
        self.outputs
    }
    fn capture_pane(&self) -> Option<String> {
        self.look("pane");
        Some(self.pane.into())
    }
    fn session_death_diagnostics(&self) -> SessionDeathDiagnostics {
        self.look("machine");
        SessionDeathDiagnostics {
            tmux_server_alive: Some(true),
            mem_available_kb: Some(2048),
            swap_free_kb: Some(512),
            correlated_deaths: 1,
            harness_error: None,
        }
    }
    fn session_closed_at(&self) -> Option<SystemTime> {
        self.look("closing time");
        self.closed_at
    }
}

/// The end of a transcript: files that harnesses wrote (`crates/pdo-harness/tests/fixtures`) and
/// the lines below, one after the other. `none` when there is no transcript.
fn transcript(names: &str, written: SystemTime) -> Option<TranscriptTail> {
    let line = |name: &str| match name {
        "claude_woken" => {
            r#"{"type":"user","message":{"role":"user","content":"<task-notification><status>completed</status></task-notification>"}}"#
        }
        "copilot_starts" => r#"{"type":"assistant.turn_start","data":{"turnId":"9"}}"#,
        "copilot_ends" => r#"{"type":"assistant.turn_end","data":{"turnId":"9"}}"#,
        "copilot_error" => {
            r#"{"type":"session.error","data":{"errorType":"query","message":"No answer from the model"}}"#
        }
        "pi_ends" => {
            r#"{"type":"message","message":{"role":"assistant","content":[],"stopReason":"stop"}}"#
        }
        "pi_error" => {
            r#"{"type":"message","message":{"role":"assistant","content":[],"stopReason":"error"}}"#
        }
        "pi_user" => {
            r#"{"type":"message","message":{"role":"user","content":[{"type":"text","text":"go on"}]}}"#
        }
        _ => "",
    };
    let read = |name: &str| match line(name) {
        "" => {
            let fixtures = concat!(env!("CARGO_MANIFEST_DIR"), "/../pdo-harness/tests/fixtures");
            std::fs::read_to_string(format!("{fixtures}/{name}.jsonl")).expect(name)
        }
        line => format!("{line}\n"),
    };
    (names != "none").then(|| TranscriptTail {
        text: names.split(" + ").map(read).collect(),
        mtime: written,
    })
}

/// An event on one line.
fn told(event: &Event) -> String {
    let kind = serde_json::json!(event.kind);
    let node = event.node_id.iter().map(|node| format!(" {node}"));
    let iter = event.iter.iter().map(|iter| format!("#{iter}"));
    let payload = event.payload.iter().map(|payload| format!(" {payload}"));
    let rest: String = node.chain(iter).chain(payload).collect();
    format!("{}{rest}", kind.as_str().unwrap())
}
