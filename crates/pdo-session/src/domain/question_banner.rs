//! The banner of a [declared wait](super::declared_wait) opened by a native
//! question of the harness, read off the input of its hook. Pure.

use super::declared_wait::MESSAGE_MAX_CHARS;

/// The banner of a wait the native question tool opens, read off the JSON input
/// of the hook that runs before it (`tool_input.questions[].question`): the
/// first question, followed by « (+N) » when the dialog holds N more, the whole
/// within [`MESSAGE_MAX_CHARS`] (the question gives way, never the count).
/// `None` for an input that cannot be read: the wait is declared without a
/// message, never refused.
pub fn banner_from_hook_input(input: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(input).ok()?;
    let questions = value.get("tool_input")?.get("questions")?.as_array()?;
    let first = questions
        .first()?
        .get("question")?
        .as_str()
        .map(|q| q.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|q| !q.is_empty())?;
    let more = questions.len() - 1;
    let suffix = if more > 0 {
        format!(" (+{more})")
    } else {
        String::new()
    };
    let room = MESSAGE_MAX_CHARS - suffix.chars().count();
    let question = if first.chars().count() <= room {
        first
    } else {
        let mut cut: String = first.chars().take(room - 1).collect();
        cut.push('…');
        cut
    };
    Some(format!("{question}{suffix}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hook_input(questions: &[&str]) -> String {
        serde_json::json!({
            "hook_event_name": "PreToolUse",
            "tool_name": "AskUserQuestion",
            "tool_input": {
                "questions": questions
                    .iter()
                    .map(|q| serde_json::json!({ "question": q, "options": [] }))
                    .collect::<Vec<_>>()
            }
        })
        .to_string()
    }

    #[test]
    fn the_banner_is_the_first_question() {
        assert_eq!(
            banner_from_hook_input(&hook_input(&["Strip or card?"])).as_deref(),
            Some("Strip or card?")
        );
    }

    #[test]
    fn the_banner_counts_the_other_questions() {
        assert_eq!(
            banner_from_hook_input(&hook_input(&["Strip or card?", "Dark?", "Font?"])).as_deref(),
            Some("Strip or card? (+2)")
        );
    }

    #[test]
    fn the_banner_is_truncated_to_the_cap_and_keeps_the_count() {
        let long = "q".repeat(300);
        let one = banner_from_hook_input(&hook_input(&[&long])).unwrap();
        assert_eq!(one.chars().count(), MESSAGE_MAX_CHARS);
        assert!(one.ends_with('…'));
        let many = banner_from_hook_input(&hook_input(&[&long, "b", "c"])).unwrap();
        assert_eq!(many.chars().count(), MESSAGE_MAX_CHARS);
        assert!(many.ends_with("… (+2)"), "{many}");
    }

    #[test]
    fn an_unreadable_hook_input_gives_no_banner() {
        assert_eq!(banner_from_hook_input("not json"), None);
        assert_eq!(banner_from_hook_input("{}"), None);
        assert_eq!(banner_from_hook_input(&hook_input(&[])), None);
        assert_eq!(banner_from_hook_input(&hook_input(&["   "])), None);
    }
}
