//! How the gestures of `pdo run` send a command and say its answer.

use anyhow::Result;
use pdo_platform::adapters::cli::daemon::{print_json, segment, Answer, Daemon};
use serde_json::Value;

/// One Pipeline Manager command on `run_id`, as the UI sends it.
pub(super) fn command(daemon: &Daemon, run_id: &str, body: Value) -> Result<Value> {
    value(daemon.post(&format!("/runs/{}/commands", segment(run_id)), Some(&body))?)
}

/// A successful answer as JSON; a plain-text body as a JSON string.
pub(super) fn value(answer: Answer) -> Result<Value> {
    let answer = answer.ok()?;
    Ok(answer
        .json()
        .unwrap_or_else(|_| Value::String(answer.text().trim().to_string())))
}

/// `--json`: the daemon's answer; else the line.
pub(super) fn said(answer: &Value, json: bool, line: &str) {
    if json {
        print_json(answer);
    } else {
        println!("{line}");
    }
}

/// `--json`: the daemon's answer; else its text rendering.
pub(super) fn shown(value: &Value, json: bool, text: fn(&Value) -> String) {
    if json {
        print_json(value);
    } else {
        print!("{}", text(value));
    }
}
