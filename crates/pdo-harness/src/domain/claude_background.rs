//! Whether a Claude Code transcript tail shows **background work** still open
//! (CORE-496, ADR-0113): a command, a monitor or a subagent the agent launched
//! in the background, whose end will wake it. Pure: the tail in, a fact out.
//!
//! Read off the forms measured on Claude Code 2.1.336 (the fixtures under
//! `tests/fixtures/background_work/`):
//!
//! - **a launch**: a `tool_use` whose input says `run_in_background: true`
//!   (`Bash`, `Agent`), a `Monitor` call, or a `tool_result` whose
//!   `toolUseResult` names a background task (`backgroundTaskId`: a command
//!   Claude Code moved to the background itself; `isAsync`: an async agent).
//!   The launch's `tool_result` gives the task's id (`backgroundTaskId`,
//!   `taskId`, `agentId`); a launch whose result is an error opened nothing;
//! - **an end**: a `<task-notification>` (a `user` turn, the `queued_command`
//!   attachment of a notification that arrived mid-turn, or the
//!   `queue-operation` record that queues it: once queued, the work has ended,
//!   and a queued notice is sometimes delivered nowhere else in the transcript)
//!   naming the work by its `<tool-use-id>` or its `<task-id>`, with a terminal
//!   `<status>` (`completed`, `failed`, `killed`, `stopped`), or a monitor's
//!   expiry notice; or the agent stopping it (`TaskStop`, and the older
//!   `KillShell` / `KillBash`).
//!
//! Neither a monitor's event (a notification with no `<status>`) nor an agent's
//! interim notice (« … is waiting on its own background work », sent with
//! `completed` while its own children run) ends anything.
//!
//! The direction of the error (ADR-0113 §4): the transcript is no documented
//! contract, so an unrecognized launch does not count, and an unrecognized end
//! leaves the work open. A launch outside the tail's window is not seen, so it
//! does not count either; an end whose launch is outside closes nothing.

/// The statuses of a `<task-notification>` that end the work it names.
const TERMINAL_STATUSES: &[&str] = &["completed", "failed", "killed", "stopped"];

/// The agent's interim notice, by its summary or its note: the subagent
/// stopped, its own children still run.
const INTERIM_SUMMARY: &str = "is waiting on its own background work";
const INTERIM_NOTE: &str = "still running";

/// The wording of a monitor's last notice when its time is up.
const MONITOR_EXPIRY: &[&str] = &["Monitor expired", "Monitor timed out"];

/// The tools an agent stops a background task with, and the input field that
/// names the task.
const STOP_TOOLS: &[(&str, &str)] = &[
    ("TaskStop", "task_id"),
    ("KillShell", "shell_id"),
    ("KillBash", "bash_id"),
];

/// One piece of background work seen launched in the tail.
#[derive(Debug)]
struct Work {
    tool_use_id: String,
    task_id: Option<String>,
}

#[derive(Default)]
struct OpenWork(Vec<Work>);

impl OpenWork {
    fn launch(&mut self, tool_use_id: &str, task_id: Option<String>) {
        if !self.0.iter().any(|w| w.tool_use_id == tool_use_id) {
            self.0.push(Work {
                tool_use_id: tool_use_id.to_string(),
                task_id,
            });
        }
    }

    fn find(&mut self, tool_use_id: &str) -> Option<&mut Work> {
        self.0.iter_mut().find(|w| w.tool_use_id == tool_use_id)
    }

    /// End the work named by its tool-use id or its task id.
    fn end(&mut self, tool_use_id: Option<&str>, task_id: Option<&str>) {
        self.0.retain(|w| {
            let by_use = tool_use_id.is_some_and(|id| id == w.tool_use_id);
            let by_task = task_id.is_some_and(|id| w.task_id.as_deref() == Some(id));
            !(by_use || by_task)
        });
    }
}

/// Whether the transcript `tail` shows background work still open. Unparseable
/// lines are skipped, which makes a byte-clipped tail safe.
pub(crate) fn background_work_open(tail: &str) -> bool {
    !open_work(tail).0.is_empty()
}

fn open_work(tail: &str) -> OpenWork {
    let mut open = OpenWork::default();
    for line in tail.lines() {
        let Ok(record) = serde_json::from_str::<serde_json::Value>(line.trim()) else {
            continue;
        };
        match record.get("type").and_then(|t| t.as_str()) {
            Some("assistant") => read_assistant(&record, &mut open),
            Some("user") => read_user(&record, &mut open),
            Some("queue-operation") => {
                if let Some(content) = record["content"].as_str() {
                    read_notifications(content, &mut open);
                }
            }
            Some("attachment") => {
                let attachment = &record["attachment"];
                if attachment["type"] == "queued_command" {
                    if let Some(prompt) = attachment["prompt"].as_str() {
                        read_notifications(prompt, &mut open);
                    }
                }
            }
            _ => {}
        }
    }
    open
}

fn blocks(record: &serde_json::Value) -> &[serde_json::Value] {
    record["message"]["content"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
}

/// The launches and the stops the agent's own tool calls say.
fn read_assistant(record: &serde_json::Value, open: &mut OpenWork) {
    for block in blocks(record) {
        if block["type"] != "tool_use" {
            continue;
        }
        let (Some(id), Some(name)) = (block["id"].as_str(), block["name"].as_str()) else {
            continue;
        };
        let input = &block["input"];
        if input["run_in_background"] == true || name == "Monitor" {
            open.launch(id, None);
        }
        if let Some((_, field)) = STOP_TOOLS.iter().find(|(tool, _)| *tool == name) {
            if let Some(task) = input[*field].as_str() {
                open.end(Some(task), Some(task));
            }
        }
    }
}

/// The task id a launch's `tool_result` gives, from its structured
/// `toolUseResult`, else from its text.
fn launched_task_id(record: &serde_json::Value, block: &serde_json::Value) -> Option<String> {
    let result = &record["toolUseResult"];
    ["backgroundTaskId", "taskId", "agentId"]
        .iter()
        .find_map(|key| result[*key].as_str())
        .map(str::to_string)
        .or_else(|| task_id_in_text(&tool_result_text(block)))
}

fn tool_result_text(block: &serde_json::Value) -> String {
    match &block["content"] {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(parts) => parts
            .iter()
            .filter_map(|p| p["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// The id after one of the launch results' wordings: « running in background
/// with ID: X », « Monitor started (task X, », « agentId: X ».
fn task_id_in_text(text: &str) -> Option<String> {
    ["with ID: ", "(task ", "agentId: "]
        .iter()
        .find_map(|marker| {
            let start = text.find(marker)? + marker.len();
            let id: String = text[start..]
                .chars()
                .take_while(char::is_ascii_alphanumeric)
                .collect();
            (!id.is_empty()).then_some(id)
        })
}

/// A user turn: the results of launches, and the notifications it delivers.
fn read_user(record: &serde_json::Value, open: &mut OpenWork) {
    if let Some(text) = record["message"]["content"].as_str() {
        read_notifications(text, open);
        return;
    }
    let result = &record["toolUseResult"];
    for block in blocks(record) {
        match block["type"].as_str() {
            Some("tool_result") => {
                let Some(id) = block["tool_use_id"].as_str() else {
                    continue;
                };
                let failed = block["is_error"] == true;
                if failed {
                    open.end(Some(id), None);
                } else if let Some(work) = open.find(id) {
                    work.task_id = launched_task_id(record, block);
                } else if result["backgroundTaskId"].is_string() || result["isAsync"] == true {
                    open.launch(id, launched_task_id(record, block));
                }
            }
            Some("text") => {
                if let Some(text) = block["text"].as_str() {
                    read_notifications(text, open);
                }
            }
            _ => {}
        }
    }
}

/// The value of `<tag>…</tag>` in one notification.
fn tag<'a>(notification: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    let start = notification.find(&open)? + open.len();
    let len = notification[start..].find(&close)?;
    Some(notification[start..start + len].trim())
}

/// Every `<task-notification>` in `text` that ends the work it names.
fn read_notifications(text: &str, open: &mut OpenWork) {
    const OPEN: &str = "<task-notification>";
    const CLOSE: &str = "</task-notification>";
    let mut rest = text;
    while let Some(start) = rest.find(OPEN) {
        let body = &rest[start + OPEN.len()..];
        let end = body.find(CLOSE).unwrap_or(body.len());
        let notification = &body[..end];
        rest = &body[end..];
        if ends_its_work(notification) {
            open.end(
                tag(notification, "tool-use-id"),
                tag(notification, "task-id"),
            );
        }
    }
}

fn ends_its_work(notification: &str) -> bool {
    let terminal = tag(notification, "status").is_some_and(|s| TERMINAL_STATUSES.contains(&s));
    let summary = tag(notification, "summary").unwrap_or_default();
    let interim = summary.contains(INTERIM_SUMMARY)
        || tag(notification, "note").is_some_and(|n| n.contains(INTERIM_NOTE));
    // The summary only: a monitor's `<event>` may quote any text.
    let expired = MONITOR_EXPIRY.iter().any(|w| summary.contains(w));
    (terminal && !interim) || expired
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASH_LAUNCHED: &str =
        include_str!("../../tests/fixtures/background_work/bash_launched.jsonl");
    const BASH_COMPLETED: &str =
        include_str!("../../tests/fixtures/background_work/bash_completed.jsonl");
    const BASH_FAILED: &str =
        include_str!("../../tests/fixtures/background_work/bash_failed.jsonl");
    const BASH_STOPPED: &str =
        include_str!("../../tests/fixtures/background_work/bash_stopped.jsonl");
    const BASH_AUTO_BACKGROUNDED: &str =
        include_str!("../../tests/fixtures/background_work/bash_auto_backgrounded.jsonl");
    const BASH_AUTO_BACKGROUNDED_ENDED: &str =
        include_str!("../../tests/fixtures/background_work/bash_auto_backgrounded_ended.jsonl");
    const AGENT_LAUNCHED: &str =
        include_str!("../../tests/fixtures/background_work/agent_launched.jsonl");
    const AGENT_INTERIM: &str =
        include_str!("../../tests/fixtures/background_work/agent_interim.jsonl");
    const AGENT_FINISHED: &str =
        include_str!("../../tests/fixtures/background_work/agent_finished.jsonl");
    const MONITOR_LAUNCHED: &str =
        include_str!("../../tests/fixtures/background_work/monitor_launched.jsonl");
    const MONITOR_EVENTS: &str =
        include_str!("../../tests/fixtures/background_work/monitor_events.jsonl");
    const MONITOR_ENDED_LAUNCHED: &str =
        include_str!("../../tests/fixtures/background_work/monitor_ended_launched.jsonl");
    const MONITOR_ENDED: &str =
        include_str!("../../tests/fixtures/background_work/monitor_ended.jsonl");
    const MONITOR_STOPPED: &str =
        include_str!("../../tests/fixtures/background_work/monitor_stopped.jsonl");
    /// A real turn that ended on an assistant text: what follows a launch when
    /// the agent gives its turn back.
    const TURN_ENDED: &str = include_str!("../../tests/fixtures/turn_state/turn_ended.jsonl");

    fn cat(parts: &[&str]) -> String {
        parts.concat()
    }

    #[test]
    fn a_background_command_is_open_until_its_notification() {
        assert!(background_work_open(BASH_LAUNCHED));
        assert!(background_work_open(&cat(&[BASH_LAUNCHED, TURN_ENDED])));
        assert!(!background_work_open(&cat(&[
            BASH_LAUNCHED,
            TURN_ENDED,
            BASH_COMPLETED
        ])));
    }

    #[test]
    fn a_failed_or_stopped_command_is_closed() {
        assert!(!background_work_open(BASH_FAILED));
        assert!(!background_work_open(BASH_STOPPED));
        // Their launch alone is open.
        let launch_only: String = BASH_FAILED.lines().take(2).collect::<Vec<_>>().join("\n");
        assert!(background_work_open(&launch_only));
    }

    /// `killed` is a status the binary names but no captured transcript shows.
    #[test]
    fn a_killed_command_is_closed() {
        let killed = BASH_COMPLETED.replace("<status>completed<", "<status>killed<");
        assert!(!background_work_open(&cat(&[BASH_LAUNCHED, &killed])));
    }

    #[test]
    fn a_command_claude_moved_to_the_background_is_open() {
        assert!(background_work_open(BASH_AUTO_BACKGROUNDED));
    }

    /// Its end was only queued in that transcript, never written as a turn.
    #[test]
    fn a_queued_notification_ends_the_work() {
        assert!(!background_work_open(&cat(&[
            BASH_AUTO_BACKGROUNDED,
            BASH_AUTO_BACKGROUNDED_ENDED
        ])));
        let enqueued_only: String = BASH_AUTO_BACKGROUNDED_ENDED.lines().next().unwrap().into();
        assert!(!background_work_open(&cat(&[
            BASH_AUTO_BACKGROUNDED,
            &enqueued_only,
            "\n"
        ])));
    }

    #[test]
    fn an_interim_notice_reworded_but_with_its_note_ends_nothing() {
        let reworded = AGENT_INTERIM.replace("is waiting on its own background work", "paused");
        assert!(background_work_open(&cat(&[AGENT_LAUNCHED, &reworded])));
    }

    #[test]
    fn a_monitor_event_quoting_an_expiry_ends_nothing() {
        let quoting = MONITOR_EVENTS.replace("Rust completed success", "Monitor timed out");
        assert!(background_work_open(&cat(&[MONITOR_LAUNCHED, &quoting])));
    }

    /// The finished notice names the agent by its task id only.
    #[test]
    fn a_background_agent_is_open_through_its_interim_notice_until_it_finishes() {
        assert!(background_work_open(AGENT_LAUNCHED));
        assert!(background_work_open(&cat(&[AGENT_LAUNCHED, AGENT_INTERIM])));
        assert!(!background_work_open(&cat(&[
            AGENT_LAUNCHED,
            AGENT_INTERIM,
            AGENT_FINISHED
        ])));
    }

    #[test]
    fn a_monitor_stays_open_through_its_events() {
        assert!(background_work_open(MONITOR_LAUNCHED));
        assert!(background_work_open(&cat(&[
            MONITOR_LAUNCHED,
            MONITOR_EVENTS
        ])));
    }

    /// Delivered mid-turn, as a `queued_command` attachment.
    #[test]
    fn a_monitor_whose_source_ended_is_closed() {
        assert!(background_work_open(MONITOR_ENDED_LAUNCHED));
        assert!(!background_work_open(&cat(&[
            MONITOR_ENDED_LAUNCHED,
            MONITOR_ENDED
        ])));
    }

    /// No real expiry notice was captured on Claude Code 2.1.336: this one is
    /// built on the wording its binary carries (« [Monitor expired after … »).
    #[test]
    fn a_monitor_that_expired_is_closed() {
        let expiry = r#"{"type":"user","message":{"role":"user","content":"<task-notification>\n<task-id>bb6zglp7h</task-id>\n<summary>[Monitor expired after 30m with 3 events delivered. Re-arm it if you still need the watch.]</summary>\n</task-notification>"}}"#;
        assert!(!background_work_open(&cat(&[
            MONITOR_LAUNCHED,
            MONITOR_EVENTS,
            expiry,
            "\n"
        ])));
    }

    #[test]
    fn the_agent_stopping_a_task_closes_it() {
        assert!(!background_work_open(MONITOR_STOPPED));
    }

    #[test]
    fn a_launch_whose_result_is_an_error_opened_nothing() {
        let failed = BASH_LAUNCHED.replace("\"is_error\": false", "\"is_error\": true");
        assert!(!background_work_open(&failed));
    }

    #[test]
    fn an_unrecognized_launch_does_not_count() {
        // A tool call with no background flag, and an unknown flag spelling.
        let foreground = BASH_LAUNCHED
            .replace("\"run_in_background\": true", "\"in_background\": true")
            .replace(
                "\"backgroundTaskId\": \"bpbtuenrs\"",
                "\"task\": \"bpbtuenrs\"",
            );
        assert!(!background_work_open(&foreground));
        assert!(!background_work_open(TURN_ENDED));
        assert!(!background_work_open(""));
    }

    #[test]
    fn an_unrecognized_end_leaves_the_work_open() {
        for drift in [
            BASH_COMPLETED.replace("<status>completed<", "<status>done<"),
            BASH_COMPLETED.replace("<status>completed</status>\\n", ""),
            BASH_COMPLETED
                .replace("toolu_013KkJt8ek7Hyy4YnXuEaRxs", "toolu_other")
                .replace("bpbtuenrs", "other"),
        ] {
            assert!(
                background_work_open(&cat(&[BASH_LAUNCHED, &drift])),
                "{drift}"
            );
        }
    }

    #[test]
    fn a_launch_outside_the_window_does_not_count() {
        // The tail starts after the launch: only its end is in view.
        assert!(!background_work_open(BASH_COMPLETED));
        // The tail clips the launch mid-record: its result alone still opens it.
        let clipped = &BASH_LAUNCHED[BASH_LAUNCHED.find('\n').unwrap() - 40..];
        assert!(background_work_open(clipped));
        let nothing = &BASH_LAUNCHED[10..BASH_LAUNCHED.find('\n').unwrap()];
        assert!(!background_work_open(nothing));
    }

    #[test]
    fn a_notification_quoted_in_a_tool_result_ends_nothing() {
        let quoted = format!(
            "{BASH_LAUNCHED}{}\n",
            serde_json::json!({
                "type": "user",
                "message": { "role": "user", "content": [{
                    "type": "tool_result", "tool_use_id": "toolu_x",
                    "content": BASH_COMPLETED,
                }]},
            })
        );
        assert!(background_work_open(&quoted));
    }

    #[test]
    fn the_task_id_is_read_off_the_result_text_without_a_structured_result() {
        assert_eq!(
            task_id_in_text("Command running in background with ID: bpbtuenrs. Output"),
            Some("bpbtuenrs".into())
        );
        assert_eq!(
            task_id_in_text("Monitor started (task bb6zglp7h, expires in 30m"),
            Some("bb6zglp7h".into())
        );
        assert_eq!(
            task_id_in_text("agentId: a7a4cfcdd5da088b6 (internal ID"),
            Some("a7a4cfcdd5da088b6".into())
        );
        assert_eq!(task_id_in_text("no id here"), None);
    }
}
