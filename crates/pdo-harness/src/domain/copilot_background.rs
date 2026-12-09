//! Whether a GitHub Copilot CLI event-journal tail shows **background work**
//! still open (CORE-498, ADR-0113): a shell command or a subagent the agent
//! launched in the background, whose end will wake it. Pure: the tail in, a
//! fact out.
//!
//! Read off the forms of the journal schema `copilot` 1.0.62 ships (its
//! session-event definitions and its shell and task tools; the fixtures under
//! `tests/fixtures/background_work/copilot_*.jsonl`):
//!
//! - **a launch**, by the main agent only (an event with no top-level
//!   `agentId`): a successful `tool.execution_complete` of a `bash` /
//!   `powershell` call whose result opens on
//!   `<command started in background with shellId: X>` (a shell in `async`
//!   mode) or `<command started in detached background with shellId: X>` (with
//!   `detach: true`), or of a `task` call whose result opens on
//!   `Agent started in background with agent_id: X` (`background` mode); the
//!   tool is the one the call's `tool.execution_start` or `toolRequests` name,
//!   so a file or an output that merely quotes these words launches nothing.
//!   And a `subagent.started` whose `executionMode` is `background`;
//! - **an end**: a `system.notification` whose `kind` is `agent_completed`
//!   (completed or failed) or `agent_idle` (by `agentId`: the agent has nothing
//!   left to do until someone writes to it); a `subagent.completed` or
//!   `subagent.failed` naming the launch's `toolCallId`; and, from the main
//!   agent only like the launch (a subagent's shells are its own), a
//!   `shell_completed` or `shell_detached_completed` notification (by
//!   `shellId`) or a successful `stop_bash` / `stop_powershell`.
//!
//! A `sync` command that outlives its `initial_wait` keeps running too, but
//! the agent polls it itself (`read_bash`): it is no launch here. Nor is a
//! `write_agent` that sets an idle agent to work again: an unrecognized
//! launch, whose false wait lifts once the agent resumes.
//!
//! The direction of the error (ADR-0113 §4): the journal is no documented
//! contract, so an unrecognized launch does not count, and an unrecognized end
//! leaves the work open. A launch outside the tail's window is not seen, so it
//! does not count either; an end whose launch is outside closes nothing.

use serde_json::Value;

/// The wordings a launch's result opens on, each followed by the work's id.
const SHELL_LAUNCHES: &[&str] = &[
    "<command started in background with shellId: ",
    "<command started in detached background with shellId: ",
];
const AGENT_LAUNCH: &str = "Agent started in background with agent_id: ";

/// The tools that launch a shell, and the one that launches an agent.
const SHELL_TOOLS: &[&str] = &["bash", "powershell"];
const AGENT_TOOL: &str = "task";

/// The notification kinds that end a shell, and those that end an agent.
const SHELL_ENDS: &[&str] = &["shell_completed", "shell_detached_completed"];
const AGENT_ENDS: &[&str] = &["agent_completed", "agent_idle"];

/// The tools an agent stops a shell with; the input names it by `shellId`.
const STOP_TOOLS: &[&str] = &["stop_bash", "stop_powershell"];

/// One piece of background work seen launched in the tail.
#[derive(Debug)]
struct Work {
    tool_call_id: String,
    work_id: Option<String>,
}

#[derive(Default)]
struct OpenWork(Vec<Work>);

impl OpenWork {
    /// Open the work launched by `tool_call_id`, or name it if already open.
    fn launch(&mut self, tool_call_id: &str, work_id: Option<String>) {
        match self.0.iter_mut().find(|w| w.tool_call_id == tool_call_id) {
            Some(work) => work.work_id = work_id.or(work.work_id.take()),
            None => self.0.push(Work {
                tool_call_id: tool_call_id.to_string(),
                work_id,
            }),
        }
    }

    /// End the work named by its tool call id or its own id.
    fn end(&mut self, tool_call_id: Option<&str>, work_id: Option<&str>) {
        self.0.retain(|w| {
            let by_call = tool_call_id.is_some_and(|id| id == w.tool_call_id);
            let by_id = work_id.is_some_and(|id| w.work_id.as_deref() == Some(id));
            !(by_call || by_id)
        });
    }
}

/// The main agent's tool calls seen in the tail, by tool call id: the tool
/// each runs, and the shell each stop names.
#[derive(Default)]
struct Calls {
    tools: Vec<(String, String)>,
    stops: Vec<(String, String)>,
}

impl Calls {
    /// Note a call from its `name_field` (`name` in `toolRequests`,
    /// `toolName` in `tool.execution_start`).
    fn note(&mut self, call: &Value, name_field: &str) {
        let (Some(id), Some(name)) = (call["toolCallId"].as_str(), call[name_field].as_str())
        else {
            return;
        };
        if !self.tools.iter().any(|(known, _)| known == id) {
            self.tools.push((id.to_string(), name.to_string()));
        }
        if !STOP_TOOLS.contains(&name) {
            return;
        }
        if let Some(shell) = call["arguments"]["shellId"].as_str() {
            if !self.stops.iter().any(|(known, _)| known == id) {
                self.stops.push((id.to_string(), shell.to_string()));
            }
        }
    }

    fn tool(&self, call: &str) -> Option<&str> {
        self.tools
            .iter()
            .find(|(id, _)| id == call)
            .map(|(_, tool)| tool.as_str())
    }

    /// The shell the stop `call` names, forgotten once read.
    fn take_stop(&mut self, call: &str) -> Option<String> {
        let pos = self.stops.iter().position(|(id, _)| id == call)?;
        Some(self.stops.remove(pos).1)
    }
}

/// Whether the journal `tail` shows background work still open. Unparseable
/// lines are skipped, which makes a byte-clipped tail safe.
pub(crate) fn background_work_open(tail: &str) -> bool {
    !open_work(tail).0.is_empty()
}

fn open_work(tail: &str) -> OpenWork {
    let mut open = OpenWork::default();
    let mut calls = Calls::default();
    for line in tail.lines() {
        let Ok(event) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        let data = &event["data"];
        // A subagent's own events: its shells wake it, not the main agent.
        let main_agent = event.get("agentId").is_none_or(Value::is_null);
        match event["type"].as_str() {
            Some("assistant.message") if main_agent => {
                for request in data["toolRequests"].as_array().into_iter().flatten() {
                    calls.note(request, "name");
                }
            }
            Some("tool.execution_start") if main_agent => calls.note(data, "toolName"),
            Some("tool.execution_complete") if main_agent => {
                let Some(call) = data["toolCallId"].as_str() else {
                    continue;
                };
                let stop = calls.take_stop(call);
                if data["success"] == false {
                    continue;
                }
                if let Some(shell) = stop {
                    open.end(None, Some(&shell));
                } else if let Some(id) = calls.tool(call).and_then(|t| launched_id(t, data)) {
                    open.launch(call, Some(id));
                }
            }
            Some("subagent.started") if main_agent => {
                if data["executionMode"] == "background" {
                    if let Some(call) = data["toolCallId"].as_str() {
                        open.launch(call, None);
                    }
                }
            }
            Some("subagent.completed" | "subagent.failed") => {
                open.end(data["toolCallId"].as_str(), None);
            }
            Some("system.notification") => {
                let kind = &data["kind"];
                let ty = kind["type"].as_str().unwrap_or_default();
                if SHELL_ENDS.contains(&ty) && main_agent {
                    open.end(None, kind["shellId"].as_str());
                } else if AGENT_ENDS.contains(&ty) {
                    open.end(None, kind["agentId"].as_str());
                }
            }
            _ => {}
        }
    }
    open
}

/// The id of the work the result of a `tool` call says it started in the
/// background: the result must open on that tool's launch wording.
fn launched_id(tool: &str, data: &Value) -> Option<String> {
    let result = &data["result"];
    let text = result["content"]
        .as_str()
        .or_else(|| result["detailedContent"].as_str())?
        .trim_start();
    if SHELL_TOOLS.contains(&tool) {
        SHELL_LAUNCHES
            .iter()
            .find_map(|marker| id_after(text, marker, '>'))
    } else if tool == AGENT_TOOL {
        id_after(text, AGENT_LAUNCH, '.')
    } else {
        None
    }
}

/// The id right after `marker`, which `text` opens on, up to whitespace,
/// `end`, or the end.
fn id_after(text: &str, marker: &str, end: char) -> Option<String> {
    let rest = text.strip_prefix(marker)?;
    let word = rest.split(char::is_whitespace).next().unwrap_or_default();
    let id = word.trim_end_matches(end);
    (!id.is_empty()).then(|| id.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHELL_LAUNCHED: &str =
        include_str!("../../tests/fixtures/background_work/copilot_shell_launched.jsonl");
    const SHELL_COMPLETED: &str =
        include_str!("../../tests/fixtures/background_work/copilot_shell_completed.jsonl");
    const SHELL_STOPPED: &str =
        include_str!("../../tests/fixtures/background_work/copilot_shell_stopped.jsonl");
    const DETACHED_LAUNCHED: &str =
        include_str!("../../tests/fixtures/background_work/copilot_shell_detached_launched.jsonl");
    const DETACHED_COMPLETED: &str =
        include_str!("../../tests/fixtures/background_work/copilot_shell_detached_completed.jsonl");
    const AGENT_LAUNCHED: &str =
        include_str!("../../tests/fixtures/background_work/copilot_agent_launched.jsonl");
    const AGENT_COMPLETED: &str =
        include_str!("../../tests/fixtures/background_work/copilot_agent_completed.jsonl");
    const AGENT_IDLE: &str =
        include_str!("../../tests/fixtures/background_work/copilot_agent_idle.jsonl");
    const SUBAGENT_FAILED: &str =
        include_str!("../../tests/fixtures/background_work/copilot_subagent_failed.jsonl");
    const TURN_ENDED: &str = include_str!("../../tests/fixtures/transcript/copilot.jsonl");

    fn open(parts: &[&str]) -> bool {
        background_work_open(&parts.concat())
    }

    #[test]
    fn a_journal_without_background_work_has_nothing_open() {
        assert!(!open(&[TURN_ENDED]));
        assert!(!open(&[""]));
    }

    #[test]
    fn an_async_shell_is_open_until_its_completion_notification() {
        assert!(open(&[SHELL_LAUNCHED]));
        assert!(!open(&[SHELL_LAUNCHED, SHELL_COMPLETED]));
    }

    #[test]
    fn a_detached_shell_is_open_until_its_completion_notification() {
        assert!(open(&[DETACHED_LAUNCHED]));
        assert!(!open(&[DETACHED_LAUNCHED, DETACHED_COMPLETED]));
    }

    #[test]
    fn a_shell_the_agent_stops_is_closed() {
        assert!(!open(&[SHELL_LAUNCHED, SHELL_STOPPED]));
    }

    #[test]
    fn a_failed_stop_closes_nothing() {
        let failed = SHELL_STOPPED.replace("\"success\":true", "\"success\":false");
        assert!(open(&[SHELL_LAUNCHED, &failed]));
    }

    #[test]
    fn a_background_agent_is_open_until_it_completes_goes_idle_or_fails() {
        assert!(open(&[AGENT_LAUNCHED]));
        assert!(!open(&[AGENT_LAUNCHED, AGENT_COMPLETED]));
        assert!(!open(&[AGENT_LAUNCHED, AGENT_IDLE]));
        assert!(!open(&[AGENT_LAUNCHED, SUBAGENT_FAILED]));
        let failed = AGENT_COMPLETED.replace("\"status\":\"completed\"", "\"status\":\"failed\"");
        assert!(!open(&[AGENT_LAUNCHED, &failed]));
    }

    /// The agent's launch result alone (an older journal with no
    /// `executionMode`) opens it; the `subagent.started` alone does too.
    #[test]
    fn either_trace_of_a_background_agent_launch_opens_it() {
        let result_only: String = AGENT_LAUNCHED
            .lines()
            .filter(|l| !l.contains("subagent.started"))
            .map(|l| format!("{l}\n"))
            .collect();
        assert!(open(&[&result_only]));
        assert!(!open(&[&result_only, AGENT_COMPLETED]));
        let started_only: String = AGENT_LAUNCHED
            .lines()
            .filter(|l| !l.contains("tool.execution_complete"))
            .map(|l| format!("{l}\n"))
            .collect();
        assert!(open(&[&started_only]));
        assert!(!open(&[&started_only, SUBAGENT_FAILED]));
    }

    #[test]
    fn a_synchronous_subagent_is_no_background_work() {
        let sync = r#"{"type":"subagent.started","data":{"toolCallId":"call_sync","agentName":"explore","agentDisplayName":"Explore","agentDescription":"","executionMode":"sync"}}"#;
        assert!(!open(&[sync]));
    }

    #[test]
    fn a_shell_a_subagent_launches_does_not_count() {
        let child = SHELL_LAUNCHED.replace(
            "{\"type\":\"tool.execution_complete\"",
            "{\"agentId\":\"explore-0\",\"type\":\"tool.execution_complete\"",
        );
        assert!(!open(&[&child]));
    }

    /// A file or an output that quotes a launch's wording launches nothing:
    /// only the launch tool's own result, opening on it, does.
    #[test]
    fn a_quoted_launch_wording_opens_nothing() {
        let viewed = SHELL_LAUNCHED
            .replace("\"toolName\":\"bash\"", "\"toolName\":\"view\"")
            .replace("\"name\":\"bash\"", "\"name\":\"view\"");
        assert!(!open(&[&viewed]));
        let quoted = SHELL_LAUNCHED
            .replace("\"content\":\"<command", "\"content\":\"grep: <command")
            .replace(
                "\"detailedContent\":\"<command",
                "\"detailedContent\":\"x <command",
            );
        assert!(!open(&[&quoted]));
        let crossed = AGENT_LAUNCHED
            .replace("\"toolName\":\"task\"", "\"toolName\":\"bash\"")
            .replace("\"name\":\"task\"", "\"name\":\"bash\"")
            .replace(
                "\"executionMode\":\"background\"",
                "\"executionMode\":\"sync\"",
            );
        assert!(!open(&[&crossed]), "an agent's wording from a shell");
    }

    /// The launch's tool is unknown when its call is outside the window.
    #[test]
    fn a_launch_whose_call_is_outside_the_window_opens_nothing() {
        let result_only: String = SHELL_LAUNCHED
            .lines()
            .filter(|l| !l.contains("tool.execution_start") && !l.contains("toolRequests"))
            .map(|l| format!("{l}\n"))
            .collect();
        assert!(!open(&[&result_only]));
    }

    /// A subagent's shell numbers are its own: its stop or its shell's end
    /// never closes the main agent's.
    #[test]
    fn a_subagents_shell_end_or_stop_closes_nothing_of_the_main_agent() {
        let child_end = SHELL_COMPLETED.replace(
            "{\"type\":\"system.notification\"",
            "{\"agentId\":\"explore-0\",\"type\":\"system.notification\"",
        );
        assert!(open(&[SHELL_LAUNCHED, &child_end]));
        let child_stop =
            SHELL_STOPPED.replace("{\"type\":", "{\"agentId\":\"explore-0\",\"type\":");
        assert!(open(&[SHELL_LAUNCHED, &child_stop]));
    }

    #[test]
    fn a_failed_launch_opens_nothing() {
        let failed = SHELL_LAUNCHED.replace("\"success\":true", "\"success\":false");
        assert!(!open(&[&failed]));
    }

    /// ADR-0113 §4: an end whose wording is unknown leaves the work open; an
    /// end for other work closes nothing.
    #[test]
    fn an_unrecognized_or_foreign_end_leaves_the_work_open() {
        let unknown = SHELL_COMPLETED.replace("\"shell_completed\"", "\"shell_finished\"");
        assert!(open(&[SHELL_LAUNCHED, &unknown]));
        let other = SHELL_COMPLETED.replace("\"shellId\":\"3\"", "\"shellId\":\"4\"");
        assert!(open(&[SHELL_LAUNCHED, &other]));
    }

    #[test]
    fn an_end_whose_launch_is_outside_the_window_closes_nothing_and_breaks_nothing() {
        assert!(!open(&[SHELL_COMPLETED]));
        assert!(!open(&[AGENT_COMPLETED]));
    }

    #[test]
    fn torn_lines_are_skipped() {
        assert!(open(&["{not json\n", SHELL_LAUNCHED, "garbage\n"]));
    }

    #[test]
    fn the_id_is_read_up_to_its_closing_mark() {
        assert_eq!(
            id_after(
                "<command started in background with shellId: 3>",
                SHELL_LAUNCHES[0],
                '>'
            ),
            Some("3".into())
        );
        assert_eq!(
            id_after(
                "Agent started in background with agent_id: explore-0. You'll be notified",
                AGENT_LAUNCH,
                '.'
            ),
            Some("explore-0".into())
        );
        assert_eq!(id_after("no launch", AGENT_LAUNCH, '.'), None);
        assert_eq!(
            id_after(
                "see: Agent started in background with agent_id: x.",
                AGENT_LAUNCH,
                '.'
            ),
            None,
            "only a text that opens on the wording"
        );
    }
}
