//! The repositories a fire refreshes before its cut (#804).

use pdo_run::application::create_run::TargetRepoInput;

use crate::application::ports::FetchTarget;

/// Every repository a Trigger fire is about to cut from, **primary first** (#804),
/// with the branch it is cut from.
///
/// Takes the Trigger's stored fields verbatim (the secondary list is raw JSON
/// TEXT, see [`crate::domain::trigger::Trigger::target_repos`]) and mirrors the very
/// normalisation the Run's create chokepoint applies: the scalars are the primary's when
/// set, else row 0 of the list. Blanks and duplicates fall out — a repo named twice
/// is one repo to fetch, cut from the first branch it is given — and the ORDER is
/// what makes "primary first" decidable by the caller, which reports only the
/// primary's failure.
///
/// Pure, and separate from the fetch, so the list rule is testable without git: a
/// malformed `target_repos` deferring to a mono-repo fire is the same rule the fire
/// itself applies, and the two must not drift.
pub fn fetch_targets(
    target_repo: Option<&str>,
    source_branch: Option<&str>,
    target_repos_json: Option<&str>,
) -> Vec<FetchTarget> {
    let rows = target_repos_json
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| serde_json::from_str::<Vec<TargetRepoInput>>(s).ok())
        .unwrap_or_default();
    let primary = (
        target_repo.map(str::to_string),
        source_branch.map(str::to_string),
    );

    let mut targets: Vec<FetchTarget> = Vec::new();
    // Row 0 with a blank scalar: the primary, `source_branch` its branch.
    let scalar_is_blank = named(target_repo).is_none();
    let rows = rows.into_iter().enumerate().map(|(index, row)| {
        let scalar = source_branch.filter(|_| scalar_is_blank && index == 0);
        let branch = named(scalar).map(str::to_string).or(row.base_branch);
        (Some(row.repo), branch)
    });
    for (repo, branch) in std::iter::once(primary).chain(rows) {
        let Some(repo) = named(repo.as_deref()) else {
            continue;
        };
        let branch = named(branch.as_deref()).map(str::to_string);
        match targets.iter_mut().find(|target| target.repo == repo) {
            Some(known) => known.branch = known.branch.take().or(branch),
            None => targets.push(FetchTarget {
                repo: repo.to_string(),
                branch,
            }),
        }
    }
    targets
}

/// A field that is not blank, trimmed.
fn named(field: Option<&str>) -> Option<&str> {
    field.map(str::trim).filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(repo: &str, branch: Option<&str>) -> FetchTarget {
        FetchTarget {
            repo: repo.into(),
            branch: branch.map(str::to_string),
        }
    }

    #[test]
    fn trigger_fetch_targets_leads_with_the_primary_and_fetches_a_repo_once() {
        let targets = fetch_targets(
            Some("/repos/primary"),
            Some("origin/main"),
            Some(r#"[{"repo":"/repos/primary"},{"repo":"/repos/lib","base_branch":"second/x"}]"#),
        );
        assert_eq!(
            targets,
            vec![
                target("/repos/primary", Some("origin/main")),
                target("/repos/lib", Some("second/x"))
            ],
            "the primary leads (its failure is the one the Run shows) and the row-0 \
             echo of it is not a second repo to fetch"
        );
    }

    #[test]
    fn trigger_fetch_targets_takes_row_zero_as_the_primary_when_the_scalar_is_blank() {
        // The multi-repo modal carries the primary in row 0; the create chokepoint
        // normalises exactly this way, and the fetch order must agree with it.
        let rows = r#"[{"repo":"/repos/a","base_branch":"dev"},{"repo":"/repos/b"}]"#;
        assert_eq!(
            fetch_targets(Some("   "), None, Some(rows)),
            vec![target("/repos/a", Some("dev")), target("/repos/b", None)]
        );
        assert_eq!(
            fetch_targets(None, Some("origin/main"), Some(rows))[0],
            target("/repos/a", Some("origin/main")),
            "the scalar branch is the primary's"
        );
        assert_eq!(
            fetch_targets(Some("/repos/a"), None, Some(rows))[0],
            target("/repos/a", Some("dev")),
            "row 0 names the branch the scalar does not"
        );
    }

    #[test]
    fn trigger_fetch_targets_defers_to_a_mono_repo_fire_on_an_unreadable_list() {
        // Same rule the fire itself applies to `target_repos`: blank, absent or
        // malformed all mean "mono-repo", never "no repo at all".
        for stored in [None, Some(""), Some("not json")] {
            assert_eq!(
                fetch_targets(Some("/repos/only"), None, stored),
                vec![target("/repos/only", None)],
                "stored list {stored:?} must leave the primary standing"
            );
        }
    }
}
