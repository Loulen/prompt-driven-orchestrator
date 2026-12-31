//! The repositories `pdo trigger create` and `update` send, in the one shape
//! the daemon and the form read: `target_repos[0]` is the main repository, the
//! secondary ones follow.

use anyhow::{Context, Result};
use pdo_platform::adapters::cli::daemon::absolute_path;
use serde_json::{json, Value};

/// The `target_repos` of the body, `None` to leave it out. `main` and
/// `secondaries` come from the flags; what they leave unsaid is read in
/// `stored`, the Trigger updated (`Null` for a new one).
pub(super) fn target_repos(
    main: Option<&str>,
    secondaries: Vec<Value>,
    stored: &Value,
) -> Result<Option<Value>> {
    if main.is_none() && secondaries.is_empty() {
        return Ok(None);
    }
    let list: Vec<Value> = stored["target_repos"]
        .as_str()
        .and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_default();
    let stored_main = stored["target_repo"]
        .as_str()
        .filter(|repo| !repo.trim().is_empty())
        .or_else(|| list.first().and_then(|row| row["repo"].as_str()));
    // A list stored without its main repository holds secondaries only.
    let (head, others) = match list.split_first() {
        Some((head, others)) if stored_main.is_some_and(|repo| names(head, repo)) => {
            (Some(head), others)
        }
        _ => (None, list.as_slice()),
    };
    let main = main
        .or(stored_main)
        .context("name the main repository of these secondary ones: --repo <path>")?;
    if secondaries.is_empty() && list.is_empty() {
        return Ok(None);
    }
    // Naming the main repository among the secondary ones, first or not, gives
    // its row: the daemon refuses a repository that is its own secondary.
    let replaced = !secondaries.is_empty();
    let rows = if replaced {
        secondaries
    } else {
        others.to_vec()
    };
    let (given, secondaries): (Vec<Value>, Vec<Value>) =
        rows.into_iter().partition(|row| names(row, main));
    if !replaced && secondaries.is_empty() {
        return Ok(Some(Value::Null));
    }
    let head = given
        .into_iter()
        .next()
        .filter(|_| replaced)
        .or_else(|| head.filter(|row| names(row, main)).cloned())
        .unwrap_or_else(|| json!({ "repo": main }));
    Ok(Some(std::iter::once(head).chain(secondaries).collect()))
}

/// Whether `row` is `repo`, under any spelling of its path.
fn names(row: &Value, repo: &str) -> bool {
    row["repo"].as_str().is_some_and(
        |path| matches!((absolute_path(path), absolute_path(repo)), (Ok(a), Ok(b)) if a == b),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Trigger as `GET /triggers/{id}` answers it: its list is JSON text.
    fn stored(main: &str, list: Value) -> Value {
        json!({ "target_repo": main, "target_repos": list.to_string() })
    }

    #[test]
    fn a_new_trigger_lists_its_main_repository_first() {
        assert_eq!(
            target_repos(
                Some("/srv/web"),
                vec![json!({ "repo": "/srv/api" })],
                &Value::Null
            )
            .unwrap(),
            Some(json!([{ "repo": "/srv/web" }, { "repo": "/srv/api" }]))
        );
        assert_eq!(
            target_repos(Some("/srv/web"), vec![], &Value::Null).unwrap(),
            None,
            "a Trigger of one repository has no list"
        );
    }

    #[test]
    fn secondaries_without_any_main_repository_are_refused() {
        let refusal =
            target_repos(None, vec![json!({ "repo": "/srv/api" })], &Value::Null).unwrap_err();
        assert!(refusal.to_string().contains("--repo"), "{refusal}");
    }

    #[test]
    fn new_secondaries_follow_the_stored_main_repository() {
        let mono = json!({ "target_repo": "/srv/web", "target_repos": null });
        let docs = || vec![json!({ "repo": "/srv/docs", "read_only": true })];
        assert_eq!(
            target_repos(None, docs(), &mono).unwrap(),
            Some(json!([{ "repo": "/srv/web" }, { "repo": "/srv/docs", "read_only": true }]))
        );
        // Its row is kept as stored: it may be the only one to hold its branch.
        let multi = stored(
            "/srv/web",
            json!([{ "repo": "/srv/web", "base_branch": "dev" }, { "repo": "/srv/api" }]),
        );
        assert_eq!(
            target_repos(None, docs(), &multi).unwrap(),
            Some(json!([
                { "repo": "/srv/web", "base_branch": "dev" },
                { "repo": "/srv/docs", "read_only": true }
            ]))
        );
    }

    #[test]
    fn a_new_main_repository_takes_the_head_of_the_stored_list() {
        let multi = stored(
            "/srv/web",
            json!([
                { "repo": "/srv/web", "base_branch": "dev" },
                { "repo": "/srv/api", "base_branch": "main" },
                { "repo": "/srv/docs/" }
            ]),
        );
        assert_eq!(
            target_repos(Some("/srv/new"), vec![], &multi).unwrap(),
            Some(json!([
                { "repo": "/srv/new" },
                { "repo": "/srv/api", "base_branch": "main" },
                { "repo": "/srv/docs/" }
            ]))
        );
        assert_eq!(
            target_repos(Some("/srv/docs"), vec![], &multi).unwrap(),
            Some(json!([{ "repo": "/srv/docs" }, { "repo": "/srv/api", "base_branch": "main" }])),
            "a secondary that becomes the main one is listed once"
        );
        let pair = stored(
            "/srv/web",
            json!([{ "repo": "/srv/web" }, { "repo": "/srv/api" }]),
        );
        assert_eq!(
            target_repos(Some("/srv/api"), vec![], &pair).unwrap(),
            Some(Value::Null),
            "no secondary left: back to one repository"
        );
        let mono = json!({ "target_repo": "/srv/web", "target_repos": null });
        assert_eq!(target_repos(Some("/srv/new"), vec![], &mono).unwrap(), None);
    }

    #[test]
    fn a_stored_list_without_its_main_repository_is_repaired() {
        let broken = stored("/srv/web", json!([{ "repo": "/srv/api" }]));
        assert_eq!(
            target_repos(Some("/srv/web"), vec![], &broken).unwrap(),
            Some(json!([{ "repo": "/srv/web" }, { "repo": "/srv/api" }]))
        );
    }

    #[test]
    fn a_secondary_flag_naming_the_main_repository_is_its_row() {
        let given = || {
            vec![
                json!({ "repo": "/srv/web", "base_branch": "dev" }),
                json!({ "repo": "/srv/api" }),
            ]
        };
        let expected = Some(json!([
            { "repo": "/srv/web", "base_branch": "dev" },
            { "repo": "/srv/api" }
        ]));
        assert_eq!(
            target_repos(Some("/srv/web"), given(), &Value::Null).unwrap(),
            expected
        );
        let mono = json!({ "target_repo": "/srv/web", "target_repos": null });
        assert_eq!(target_repos(None, given(), &mono).unwrap(), expected);
    }

    #[test]
    fn neither_flag_leaves_the_repositories_alone() {
        let multi = stored(
            "/srv/web",
            json!([{ "repo": "/srv/web" }, { "repo": "/srv/api" }]),
        );
        assert_eq!(target_repos(None, vec![], &multi).unwrap(), None);
    }
}
