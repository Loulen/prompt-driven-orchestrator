//! `pdo node attach` and `pdo node reply`: the gestures that reach the live
//! session of a node — files imported for its agent, a message submitted to
//! it as the user's turn (the Réponse, CORE-365). Over
//! `/runs/{id}/nodes/{node}/attachments` and `/runs/{id}/nodes/{node}/reply`;
//! the rules stay behind the routes.

use std::path::PathBuf;

use anyhow::{Context, Result};
use pdo_platform::adapters::cli::daemon::{segment, Daemon};
use reqwest::blocking::multipart::{Form, Part};
use serde_json::{json, Value};

use super::run_gesture::{said, value};

/// Import `files` into the node's live session (its current iteration, or
/// `iter`).
pub(super) fn attach(
    daemon: &Daemon,
    run_id: &str,
    node_id: &str,
    files: &[PathBuf],
    iter: Option<i64>,
    json: bool,
) -> Result<()> {
    let (r, n) = (segment(run_id), segment(node_id));
    let mut form = Form::new();
    for file in files {
        let bytes =
            std::fs::read(file).with_context(|| format!("cannot read {}", file.display()))?;
        let name = file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        form = form.part("files", Part::bytes(bytes).file_name(name));
    }
    let url = match iter {
        Some(i) => format!("/runs/{r}/nodes/{n}/attachments?iter={i}"),
        None => format!("/runs/{r}/nodes/{n}/attachments"),
    };
    let answer = value(daemon.post_multipart(&url, form)?)?;
    let imported: Vec<String> = answer["files"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|f| f["path"].as_str().unwrap_or_default().to_string())
        .collect();
    said(
        &answer,
        json,
        &format!("{node_id} received {}", imported.join(", ")),
    );
    Ok(())
}

/// Submit `text` (`-`: read from stdin) to the node's agent as the user's
/// message: the Réponse. It lifts the node's wait if it shows one, and takes
/// no control of the terminal.
pub(super) fn reply(
    daemon: &Daemon,
    run_id: &str,
    node_id: &str,
    text: String,
    iter: Option<i64>,
    json: bool,
) -> Result<()> {
    let text = if text == "-" {
        std::io::read_to_string(std::io::stdin()).context("cannot read stdin")?
    } else {
        text
    };
    let (r, n) = (segment(run_id), segment(node_id));
    let answer = value(daemon.post(
        &format!("/runs/{r}/nodes/{n}/reply"),
        Some(&json!({ "iter": iter, "text": text })),
    )?)?;
    said(&answer, json, &reply_line(node_id, &answer));
    Ok(())
}

/// `worker received the reply (iter 2)`, and ` and resumed` when the reply
/// lifted the node's wait.
fn reply_line(node_id: &str, answer: &Value) -> String {
    let iter = answer["iter"].as_i64().unwrap_or(1);
    if answer["resumed"].as_bool() == Some(true) {
        format!("{node_id} received the reply (iter {iter}) and resumed")
    } else {
        format!("{node_id} received the reply (iter {iter})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_line_says_whether_the_node_resumed() {
        assert_eq!(
            reply_line("worker", &json!({ "iter": 2, "resumed": true })),
            "worker received the reply (iter 2) and resumed"
        );
        assert_eq!(
            reply_line("worker", &json!({ "iter": 1, "resumed": false })),
            "worker received the reply (iter 1)"
        );
    }
}
