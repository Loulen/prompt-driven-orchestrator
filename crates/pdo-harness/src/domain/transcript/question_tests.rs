//! The native question as the Transcript reads it (CORE-366).

use super::tests::{index, whole, CLAUDE_FIXTURE};
use super::*;
use crate::domain::probes;
use crate::domain::registry::CLAUDE;

/// CORE-366: a call of claude's native question tool carries its questions on
/// the page, then the answers its result line holds (shapes measured on
/// Claude Code 2.1.332); the latest question says whether it still waits.
#[test]
fn a_native_question_reads_its_questions_then_its_answers() {
    let call = serde_json::json!({
        "type": "assistant", "uuid": "a1", "message": {"role": "assistant", "content": [
            {"type": "tool_use", "id": "toolu_q", "name": "AskUserQuestion", "input": {"questions": [
                {"header": "Layout", "question": "Which layout?", "multiSelect": false,
                 "options": [{"label": "A", "description": "a"}, {"label": "B", "description": "b"}]},
                {"header": "Order", "question": "Which entries?", "multiSelect": true,
                 "options": [{"label": "X", "description": "x"}, {"label": "Z", "description": "z"}]}
            ]}}
        ]}
    })
    .to_string();
    let result = serde_json::json!({
        "type": "user", "uuid": "u1", "message": {"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": "toolu_q",
             "content": "Your questions have been answered: \"Which layout?\"=\"B\", \"Which entries?\"=\"X, Z\"."}
        ]},
        "toolUseResult": {"answers": {"Which layout?": "B", "Which entries?": "X, Z"}, "annotations": {}}
    })
    .to_string();

    let mut live = TranscriptIndex::new();
    live.feed(format!("{call}\n").as_bytes(), |l| {
        probes::transcript_records(CLAUDE, l)
    });
    let pending = live.last_question().unwrap();
    assert!(pending.pending);
    assert_eq!(pending.index, 0);
    assert_eq!(pending.question.questions.len(), 2);
    assert!(pending.question.questions[1].multi_select);
    let page = live.page(None, 0, 10);
    assert!(matches!(
        &page.entries[0],
        TranscriptEntry::Tool { question: Some(q), .. } if q.answers.is_none()
    ));

    live.feed(format!("{result}\n").as_bytes(), |l| {
        probes::transcript_records(CLAUDE, l)
    });
    let answered = live.last_question().unwrap();
    assert!(!answered.pending);
    assert_eq!(
        answered.question.answers,
        Some(vec!["B".to_string(), "X, Z".to_string()])
    );

    // Any other tool carries no question; no question at all reads `None`.
    let bash = whole(CLAUDE, CLAUDE_FIXTURE);
    assert!(bash.entries.iter().all(|e| !matches!(
        e,
        TranscriptEntry::Tool {
            question: Some(_),
            ..
        }
    )));
    assert_eq!(index(CLAUDE, CLAUDE_FIXTURE).last_question(), None);
}
