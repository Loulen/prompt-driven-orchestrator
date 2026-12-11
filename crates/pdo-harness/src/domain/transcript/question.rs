//! A **native question** read from a transcript (CONTEXT.md « Question
//! native », CORE-366): the questions a harness's native question tool put to
//! the user — read off the tool call's input — and, once the dialog closed on
//! an answer, what the user chose — read off the tool's result. The Mode
//! Conversation renders it as a card; the answer gesture reads which one waits.

use serde::Serialize;
use serde_json::Value;
use ts_rs::TS;

/// One option of a question: what the dialog lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "NativeQuestionOption")]
pub struct QuestionOption {
    pub label: String,
    /// The option's one-line explanation; empty when the agent gave none.
    pub description: String,
    /// What the dialog shows beside the option while it is focused (claude's
    /// `preview`: a table, a mockup, a snippet), in Markdown; absent when the
    /// agent gave none.
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
}

/// One question of a native question tool's dialog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "NativeQuestionItem")]
pub struct QuestionItem {
    /// The short tag the dialog's tabs show (« Layout »); may be empty.
    pub header: String,
    pub question: String,
    /// Several options may be checked (else one, which answers at once).
    pub multi_select: bool,
    pub options: Vec<QuestionOption>,
}

/// The questions of one call of the native question tool, and the answers
/// once the user gave them (one per question, in order, as the harness wrote
/// them: an option's label, the labels joined by `, `, or the text typed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "NativeQuestion")]
pub struct NativeQuestion {
    pub questions: Vec<QuestionItem>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answers: Option<Vec<String>>,
}

impl NativeQuestion {
    /// The answers the harness wrote, keyed by question text, put in the
    /// questions' order (a question it did not name reads empty). Two
    /// questions with the same text read the same answer: the harness keys
    /// them by text alone.
    pub(super) fn answered(&mut self, by_question: &[(String, String)]) {
        self.answers = Some(
            self.questions
                .iter()
                .map(|q| {
                    by_question
                        .iter()
                        .find(|(text, _)| *text == q.question)
                        .map(|(_, answer)| answer.clone())
                        .unwrap_or_default()
                })
                .collect(),
        );
    }
}

/// The latest native question of a transcript, and where it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastQuestion {
    /// The tool call's entry index.
    pub index: u32,
    pub question: NativeQuestion,
    /// No result yet: the dialog is open (or the session died in it).
    pub pending: bool,
}

/// The questions of a question tool's input shaped as claude's
/// `AskUserQuestion` writes it (`questions[]` of `{header, question,
/// multiSelect, options[]: {label, description, preview?}}`); `None` when it holds none,
/// or when one of them cannot be read whole (a question with no text or no
/// option, an option with no label): the dialog would list what the card
/// leaves out, and the keys of the card would pick the wrong rows.
pub(crate) fn questions_of(input: &Value) -> Option<Vec<QuestionItem>> {
    let text = |v: &Value, key: &str| {
        v.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let questions = input
        .get("questions")?
        .as_array()?
        .iter()
        .map(|q| {
            let question = text(q, "question");
            let options = q
                .get("options")?
                .as_array()?
                .iter()
                .map(|o| {
                    let label = text(o, "label");
                    let preview = text(o, "preview");
                    (!label.is_empty()).then(|| QuestionOption {
                        label,
                        description: text(o, "description"),
                        preview: (!preview.trim().is_empty()).then_some(preview),
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            (!question.is_empty() && !options.is_empty()).then(|| QuestionItem {
                header: text(q, "header"),
                question,
                multi_select: q.get("multiSelect").and_then(Value::as_bool) == Some(true),
                options,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    (!questions.is_empty()).then_some(questions)
}

/// The answers a question tool's result carries (`{question text: answer}`).
pub(crate) fn answers_of(answers: &Value) -> Option<Vec<(String, String)>> {
    let map = answers.as_object()?;
    Some(
        map.iter()
            .map(|(question, answer)| {
                let answer = match answer {
                    Value::String(s) => s.clone(),
                    Value::Array(items) => items
                        .iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(", "),
                    other => other.to_string(),
                };
                (question.clone(), answer)
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_questions_are_read_off_the_tool_input() {
        let input = json!({"questions": [
            {"header": "Layout", "question": "Which layout?", "multiSelect": false,
             "options": [{"label": "A", "description": "a"}, {"label": "B"}]},
            {"question": "Which entries?", "multiSelect": true,
             "options": [{"label": "X", "description": "x"}]}
        ]});
        let questions = questions_of(&input).unwrap();
        assert_eq!(questions.len(), 2);
        assert_eq!(questions[0].header, "Layout");
        assert!(!questions[0].multi_select);
        assert_eq!(questions[0].options[1].description, "");
        assert_eq!(questions[0].options[0].preview, None);
        assert!(questions[1].multi_select);
        assert_eq!(questions_of(&json!({"questions": []})), None);
        // Anything the card cannot show whole is no card: the keys would miss.
        let no_text = json!({"questions": [{"question": "", "options": [{"label": "A"}]}]});
        assert_eq!(questions_of(&no_text), None);
        let no_label =
            json!({"questions": [{"question": "Q?", "options": [{"label": "A"}, {"label": ""}]}]});
        assert_eq!(questions_of(&no_label), None);
        assert_eq!(questions_of(&json!({"command": "ls"})), None);
    }

    #[test]
    fn an_option_carries_its_preview() {
        let input = json!({"questions": [
            {"question": "Approve?", "options": [
                {"label": "Approve these values", "preview": "| Blank | Value |\n|---|---|"},
                {"label": "Change a value", "preview": "  "}
            ]}
        ]});
        let options = &questions_of(&input).unwrap()[0].options;
        assert_eq!(
            options[0].preview.as_deref(),
            Some("| Blank | Value |\n|---|---|")
        );
        // A blank preview is no preview: nothing to show beside the option.
        assert_eq!(options[1].preview, None);
        let json = serde_json::to_value(&options[1]).unwrap();
        assert!(json.get("preview").is_none(), "{json}");
    }

    #[test]
    fn the_answers_are_put_in_the_questions_order() {
        let mut question = NativeQuestion {
            questions: questions_of(&json!({"questions": [
                {"question": "First?", "options": [{"label": "A"}]},
                {"question": "Second?", "options": [{"label": "B"}]},
                {"question": "Third?", "options": [{"label": "C"}]}
            ]}))
            .unwrap(),
            answers: None,
        };
        let answers =
            answers_of(&json!({"Second?": "B", "First?": "my own", "Other?": "x"})).unwrap();
        question.answered(&answers);
        assert_eq!(
            question.answers,
            Some(vec!["my own".into(), "B".into(), String::new()])
        );
        assert_eq!(
            answers_of(&json!({"Q?": ["X", "Z"]})).unwrap(),
            vec![("Q?".to_string(), "X, Z".to_string())]
        );
    }
}
