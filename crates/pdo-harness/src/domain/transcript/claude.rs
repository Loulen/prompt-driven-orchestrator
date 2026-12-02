//! `claude`'s transcript lines: `type:"user"` / `type:"assistant"` records
//! whose `message.content` is a string or an array of blocks (`text`,
//! `thinking`, `tool_use`, `tool_result`) — plus the `queued_command`
//! attachment a person's message typed during a turn becomes.

use serde_json::Value;

use super::question::{answers_of, questions_of};
use super::{str_field, text_of, Speaker, TranscriptRecord};
use crate::domain::probes::CLAUDE_QUESTION_TOOL;

/// The records of one Claude Code transcript line.
///
/// Skipped: metadata lines (no `message`), `isMeta` user turns (skill loads,
/// caveats), compaction summaries, sidechain lines (a subagent's turns in a
/// pre-split transcript), and every `thinking` / `redacted_thinking` block.
/// A line's `uuid` dedups a replayed message.
pub fn records(line: &str) -> Vec<TranscriptRecord> {
    let Ok(v) = serde_json::from_str::<Value>(line) else {
        return Vec::new();
    };
    let flagged = |key: &str| v.get(key).and_then(Value::as_bool) == Some(true);
    if flagged("isSidechain") || flagged("isMeta") || flagged("isCompactSummary") {
        return Vec::new();
    }
    let kind = v.get("type").and_then(Value::as_str);
    if kind == Some("attachment") {
        return queued_message(&v).into_iter().collect();
    }
    if !matches!(kind, Some("user") | Some("assistant")) {
        return Vec::new();
    }
    let Some(content) = v.get("message").and_then(|m| m.get("content")) else {
        return Vec::new();
    };
    let at = str_field(&v, "timestamp");
    let key = str_field(&v, "uuid");
    let speaker = if kind == Some("assistant") {
        Speaker::Agent
    } else {
        Speaker::Prompt
    };

    let mut out = Vec::new();
    let mut text = String::new();
    match content {
        Value::String(s) => text.push_str(s),
        Value::Array(blocks) => {
            for block in blocks {
                match block.get("type").and_then(Value::as_str) {
                    Some("text") => {
                        if let Some(t) = block.get("text").and_then(Value::as_str) {
                            if !text.is_empty() {
                                text.push('\n');
                            }
                            text.push_str(t);
                        }
                    }
                    Some("tool_use") if speaker == Speaker::Agent => {
                        let Some(call_id) = str_field(block, "id") else {
                            continue;
                        };
                        let name = str_field(block, "name").unwrap_or_default();
                        let input = block.get("input").cloned().unwrap_or(Value::Null);
                        // CORE-366: the native question tool's questions.
                        let questions = (name == CLAUDE_QUESTION_TOOL.tool_name)
                            .then(|| questions_of(&input))
                            .flatten();
                        out.push(TranscriptRecord::ToolCall {
                            call_id: call_id.clone(),
                            name,
                            input,
                            at: at.clone(),
                        });
                        if let Some(questions) = questions {
                            out.push(TranscriptRecord::Question { call_id, questions });
                        }
                    }
                    Some("tool_result") => {
                        let Some(call_id) = str_field(block, "tool_use_id") else {
                            continue;
                        };
                        out.push(TranscriptRecord::ToolResult {
                            call_id: call_id.clone(),
                            output: block.get("content").map(text_of).unwrap_or_default(),
                            is_error: block.get("is_error").and_then(Value::as_bool) == Some(true),
                        });
                        // The native question's answers ride on the line, keyed
                        // by question text (`toolUseResult.answers`).
                        if let Some(answers) = v
                            .get("toolUseResult")
                            .and_then(|r| r.get("answers"))
                            .and_then(answers_of)
                        {
                            out.push(TranscriptRecord::QuestionAnswers { call_id, answers });
                        }
                    }
                    // `thinking`, `redacted_thinking`, images: never shown.
                    _ => {}
                }
            }
        }
        _ => {}
    }
    if !text.trim().is_empty() {
        out.insert(
            0,
            TranscriptRecord::Message {
                speaker,
                text,
                at,
                key,
            },
        );
    }
    out
}

/// A message a person typed while the agent worked (a Réponse sent mid-turn,
/// CORE-365): Claude Code queues it and writes it as a `queued_command`
/// attachment, never as a user turn. Its task notifications and a
/// coordinator's messages ride the same attachment: skipped.
fn queued_message(v: &Value) -> Option<TranscriptRecord> {
    let attachment = v.get("attachment")?;
    let field = |key: &str| attachment.get(key).and_then(Value::as_str);
    if field("type") != Some("queued_command")
        || field("commandMode") != Some("prompt")
        || attachment.get("isMeta").and_then(Value::as_bool) == Some(true)
    {
        return None;
    }
    let origin = attachment
        .get("origin")
        .and_then(|o| o.get("kind"))
        .and_then(Value::as_str);
    if origin.is_some_and(|kind| kind != "human") {
        return None;
    }
    let text = attachment.get("prompt").map(text_of)?;
    if text.trim().is_empty() {
        return None;
    }
    Some(TranscriptRecord::Message {
        speaker: Speaker::Prompt,
        text,
        at: str_field(v, "timestamp"),
        key: str_field(v, "uuid"),
    })
}
