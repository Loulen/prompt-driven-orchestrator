//! What `pdo run create` prints of the Run it created: where it stands (in
//! line and why it waits, prepared on a Runner), whose child it is.

use crate::domain::state::RunPreparation;

/// What `pdo run create` prints of the Run it created: its id, whether it
/// waits for a Runner and where in line (API 0.46), whose child it is. A
/// waiting Run says on a second line that nothing of it has started.
pub(super) fn created_lines(
    run_id: &str,
    session: Option<&(String, String)>,
    created: &serde_json::Value,
) -> String {
    let rank = created.get("queue_rank").and_then(|v| v.as_u64());
    let preparation = RunPreparation::of_payload(created.get("preparation"));
    let state = match (rank, &preparation) {
        (Some(rank), _) => format!("created, waiting for a Runner · {} in line", ordinal(rank)),
        (None, Some(preparation)) => format!(
            "created, preparing on {} · {}",
            preparation.runner_name,
            preparation.doing()
        ),
        (None, None) => "created".to_string(),
    };
    let origin = match session {
        Some((parent_run, parent_node)) => {
            format!(" — child of run {parent_run} (node {parent_node})")
        }
        None => " (root run)".to_string(),
    };
    let mut lines = format!("Run {run_id} {state}{origin}.");
    if rank.is_some() {
        lines.push_str(&wait_reason_lines(&created["waiting"]));
        lines.push_str(
            "\nNothing has started yet: it starts by itself, in order of creation, when a Runner that can carry it has a free place.",
        );
    } else if let Some(preparation) = preparation {
        let (done, failed) = match preparation.no_repo {
            true => ("made its folder", "preparation"),
            false => ("cloned it", "clone"),
        };
        lines.push_str(&format!(
            "\nIts first node starts once its Runner has {done}; a failed {failed} fails the Run with its cause (`pdo run status`)."
        ));
    }
    lines
}

/// Why a created Run waits, when its Runner provider said it: the reason,
/// then the remedy and its link, each on a line of its own.
fn wait_reason_lines(waiting: &serde_json::Value) -> String {
    let said = |field: &str| waiting[field].as_str().filter(|s| !s.trim().is_empty());
    let Some(reason) = said("reason") else {
        return String::new();
    };
    let mut lines = format!("\nWhy: {}", sentence(reason));
    if let Some(remedy) = said("remedy") {
        lines.push_str(&format!("\nTo wait less: {}", sentence(remedy)));
    }
    if let Some(link) = waiting["link"].as_str() {
        lines.push_str(&format!("\nOpen: {link}"));
    }
    lines
}

/// A provider's words as one sentence: trimmed, ended by a full stop unless
/// they already end on `.`, `?`, `!` or `…`.
fn sentence(said: &str) -> String {
    let said = said.trim_end();
    if said.ends_with(['.', '?', '!', '…']) {
        said.to_string()
    } else {
        format!("{said}.")
    }
}

/// `1st`, `2nd`, `3rd`, `4th`, … `11th`, `12th`, `13th`, `21st`, …
fn ordinal(n: u64) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_created_run_that_waits_says_so_on_its_created_line() {
        let waiting = created_lines(
            "r",
            None,
            &serde_json::json!({"run_id": "r", "queue_rank": 2}),
        );
        let mut lines = waiting.lines();
        assert_eq!(
            lines.next(),
            Some("Run r created, waiting for a Runner · 2nd in line (root run).")
        );
        assert!(
            lines
                .next()
                .is_some_and(|l| l.starts_with("Nothing has started yet")),
            "{waiting}"
        );
        let parent = ("p".to_string(), "n".to_string());
        assert_eq!(
            created_lines(
                "r",
                Some(&parent),
                &serde_json::json!({"run_id": "r", "queue_rank": 1})
            )
            .lines()
            .next(),
            Some("Run r created, waiting for a Runner · 1st in line — child of run p (node n).")
        );
        assert_eq!(
            created_lines(
                "r",
                None,
                &serde_json::json!({"run_id": "r", "queue_rank": 1, "waiting": {
                    "reason": "Only one Runner carries it.",
                    "remedy": "Save a token in your Profile.",
                    "link": "https://pdo/#/profile"
                }})
            )
            .lines()
            .skip(1)
            .take(3)
            .collect::<Vec<_>>(),
            [
                "Why: Only one Runner carries it.",
                "To wait less: Save a token in your Profile.",
                "Open: https://pdo/#/profile"
            ]
        );
        assert_eq!(
            created_lines("r", None, &serde_json::json!({"run_id": "r"})),
            "Run r created (root run)."
        );
        assert_eq!(
            created_lines("r", Some(&parent), &serde_json::json!({"run_id": "r"})),
            "Run r created — child of run p (node n)."
        );
    }

    #[test]
    fn the_reason_and_the_remedy_end_as_one_sentence_each() {
        let said = |reason: &str, remedy: &str| {
            created_lines(
                "r",
                None,
                &serde_json::json!({"run_id": "r", "queue_rank": 1, "waiting": {
                    "reason": reason, "remedy": remedy
                }}),
            )
            .lines()
            .filter(|l| l.starts_with("Why: ") || l.starts_with("To wait less: "))
            .map(str::to_string)
            .collect::<Vec<_>>()
        };
        assert_eq!(
            said("No token saved", "Save one in your Profile"),
            [
                "Why: No token saved.",
                "To wait less: Save one in your Profile."
            ]
        );
        assert_eq!(
            said("Is the Runner up?", "Restart it!"),
            ["Why: Is the Runner up?", "To wait less: Restart it!"]
        );
        assert_eq!(
            said("It waits…  ", "Wait."),
            ["Why: It waits…", "To wait less: Wait."]
        );
        // Blank words say nothing: no line, never `Why: .`.
        assert_eq!(said("Blocked", " "), ["Why: Blocked."]);
        assert_eq!(said("  ", "Wait"), Vec::<String>::new());
    }

    #[test]
    fn a_created_run_in_preparation_names_its_runner_and_its_phase() {
        let created = serde_json::json!({
            "run_id": "r",
            "preparation": {"runner": "r1", "runner_name": "Box 1", "phase": "cloning"},
        });
        let lines = created_lines("r", None, &created);
        let mut lines = lines.lines();
        assert_eq!(
            lines.next(),
            Some("Run r created, preparing on Box 1 · cloning (root run).")
        );
        assert!(lines
            .next()
            .is_some_and(|l| l.starts_with("Its first node starts once its Runner has cloned it")));
    }

    #[test]
    fn a_created_run_without_a_repository_is_never_said_cloned() {
        let created = serde_json::json!({
            "run_id": "r",
            "preparation": {
                "runner": "r1", "runner_name": "Box 1", "phase": "cloning", "no_repo": true
            },
        });
        assert_eq!(
            created_lines("r", None, &created),
            "Run r created, preparing on Box 1 · making its folder (root run).\n\
             Its first node starts once its Runner has made its folder; a failed preparation \
             fails the Run with its cause (`pdo run status`)."
        );
    }

    #[test]
    fn ordinals_read_as_english() {
        let read: Vec<String> = [1, 2, 3, 4, 11, 12, 13, 21, 22, 101, 111]
            .into_iter()
            .map(ordinal)
            .collect();
        assert_eq!(
            read,
            [
                "1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd", "101st",
                "111th"
            ]
        );
    }
}
