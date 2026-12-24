//! The branches a Run started from, as its nodes read them: the primary's
//! branche source and the base branch of each secondary repository. Every node
//! session (agent and script) receives them in its environment, and an agent
//! reads them in its preamble, so its diffs and checks compare against the
//! right base without being told by hand.

use super::state::{RepoPin, RunState};

/// The branch the Run's primary repository was cut from.
pub const SOURCE_BRANCH_ENV: &str = "PDO_SOURCE_BRANCH";

/// The base branch of each secondary repository, as `alias=branch` lines,
/// `\n`-separated (the format of `PDO_SECONDARY_REPOS`).
pub const SECONDARY_BASE_BRANCHES_ENV: &str = "PDO_SECONDARY_BASE_BRANCHES";

/// A branch name worth handing to a node: not blank, not the detached `HEAD`.
fn named(branch: Option<&str>) -> Option<&str> {
    branch
        .map(str::trim)
        .filter(|b| !b.is_empty() && *b != "HEAD")
}

/// The Run's branche source as it recorded it: the branch it was asked for,
/// else the default branch it retained at its creation. `None` for a Run cut
/// from a detached or unnamed `HEAD`.
pub fn source_branch(run: &RunState) -> Option<&str> {
    named(run.source_branch.as_deref())
}

/// The base branch a secondary repository was pinned from; `None` when it was
/// pinned from `HEAD`.
pub fn base_branch(pin: &RepoPin) -> Option<&str> {
    named(pin.base_branch.as_deref())
}

/// The variables a node's session receives for the branches of `run`. A
/// variable with nothing to say is left out rather than set empty.
pub fn branch_env(run: &RunState) -> Vec<(String, String)> {
    let mut env = Vec::new();
    if let Some(branch) = source_branch(run) {
        env.push((SOURCE_BRANCH_ENV.to_string(), branch.to_string()));
    }
    let bases = run
        .target_repos
        .iter()
        .filter_map(|pin| base_branch(pin).map(|branch| format!("{}={branch}", pin.alias)))
        .collect::<Vec<_>>()
        .join("\n");
    if !bases.is_empty() {
        env.push((SECONDARY_BASE_BRANCHES_ENV.to_string(), bases));
    }
    env
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pin(alias: &str, base_branch: Option<&str>) -> RepoPin {
        RepoPin {
            repo: format!("/work/{alias}"),
            alias: alias.into(),
            sha: "abc".into(),
            base_branch: base_branch.map(Into::into),
            read_only: false,
        }
    }

    fn run(source_branch: Option<&str>, pins: Vec<RepoPin>) -> RunState {
        let mut run = RunState::new("r1".into(), "solo".into());
        run.source_branch = source_branch.map(Into::into);
        run.target_repos = pins;
        run
    }

    #[test]
    fn a_run_with_a_source_branch_hands_it_to_its_nodes() {
        let env = branch_env(&run(Some("integration/x"), vec![]));
        assert_eq!(
            env,
            [(SOURCE_BRANCH_ENV.to_string(), "integration/x".to_string())]
        );
    }

    #[test]
    fn a_tracking_ref_is_handed_as_the_run_recorded_it() {
        let env = branch_env(&run(Some("origin/main"), vec![]));
        assert_eq!(env[0].1, "origin/main");
    }

    #[test]
    fn a_run_cut_from_head_sets_no_source_branch() {
        assert!(branch_env(&run(None, vec![])).is_empty());
        assert!(branch_env(&run(Some("HEAD"), vec![])).is_empty());
        assert!(branch_env(&run(Some("  "), vec![])).is_empty());
    }

    #[test]
    fn each_secondary_names_its_base_branch_and_one_pinned_from_head_is_left_out() {
        let env = branch_env(&run(
            Some("main"),
            vec![
                pin("sdk", Some("dev")),
                pin("ref", None),
                pin("docs", Some("integration/y")),
            ],
        ));
        assert_eq!(
            env,
            [
                (SOURCE_BRANCH_ENV.to_string(), "main".to_string()),
                (
                    SECONDARY_BASE_BRANCHES_ENV.to_string(),
                    "sdk=dev\ndocs=integration/y".to_string()
                ),
            ]
        );
    }

    #[test]
    fn secondaries_all_pinned_from_head_set_no_base_variable() {
        let env = branch_env(&run(Some("main"), vec![pin("ref", Some("HEAD"))]));
        assert_eq!(env.len(), 1);
    }
}
