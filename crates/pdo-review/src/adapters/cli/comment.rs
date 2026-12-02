//! `pdo review comment`: one comment written on a line of the Run's diff and
//! sent, as the Review page does.

use anyhow::Result;
use pdo_platform::adapters::cli::daemon::{print_json, segment, Daemon};
use serde_json::json;

use super::diff::{comments_line, structured_diff};
use super::sent_ids;

/// The line a comment is written on, and the comment.
pub(super) struct Line {
    pub path: String,
    pub line: i64,
    pub side: &'static str,
    pub text: String,
    pub from: Option<String>,
    pub to: Option<String>,
    /// A writable secondary's alias (CORE-384); the primary by default.
    pub repo: Option<String>,
}

/// Send `c` on `run_id`. The Review page comments only a line it shows (a
/// hunk's, or one its context expanders reveal): another is refused before
/// anything is sent.
pub(super) fn send(daemon: &Daemon, run_id: &str, c: Line, json: bool) -> Result<()> {
    anyhow::ensure!(!c.text.trim().is_empty(), "--text must not be empty");
    let Line {
        path,
        line,
        side,
        text,
        from,
        to,
        repo,
    } = c;
    let diff = structured_diff(daemon, run_id, repo.clone(), from.clone(), to.clone())?;
    anyhow::ensure!(
        comments_line(daemon, run_id, repo.as_deref(), &diff, &path, side, line)?,
        "{path}:{line} ({side} side) is not a line of the Run's diff \
         (see `pdo review diff`)"
    );
    let sent = daemon
        .post(
            &format!("/runs/{}/review/comments/send", segment(run_id)),
            Some(&json!({ "comments": [{
                "path": path, "side": side, "line": line,
                "from": from, "to": to, "text": text, "repo": repo,
            }] })),
        )?
        .ok()?
        .json()?;
    if json {
        print_json(&sent);
    } else {
        let ids = sent_ids(&sent);
        println!("{} sent · {path}:{line} · run {run_id}", ids.join(", "));
    }
    Ok(())
}
