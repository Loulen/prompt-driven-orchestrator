//! `pdo run archive [--force] [--dry-run]`: the `cleanup_run` command, and
//! the **Travail retenu** it checks first. A refusal for a work not retained
//! lists, by Run and repository, what archiving would lose, then exits `1`;
//! `--dry-run` prints the same verdict and archives nothing; like the archive,
//! it may refresh the remote-tracking refs before it says a work is lost.

use anyhow::Result;
use pdo_platform::adapters::cli::daemon::{print_json, Daemon};
use reqwest::StatusCode;
use serde_json::{json, Value};

use super::run_gesture::{command, said};
use crate::domain::retained_work::WORK_NOT_RETAINED;

pub(super) fn run_archive(
    daemon: &Daemon,
    run_id: &str,
    force: bool,
    dry_run: bool,
    json: bool,
) -> Result<()> {
    let body = json!({ "kind": "cleanup_run", "force": force, "dry_run": dry_run });
    if !dry_run {
        let path = format!(
            "/runs/{}/commands",
            pdo_platform::adapters::cli::daemon::segment(run_id)
        );
        let answer = daemon.post(&path, Some(&body))?;
        if answer.status == StatusCode::CONFLICT {
            let refusal = answer.json().unwrap_or(Value::Null);
            if refusal["error"] == WORK_NOT_RETAINED {
                if json {
                    print_json(&refusal);
                } else {
                    eprint!("{}", losses(run_id, &refusal));
                }
                anyhow::bail!(
                    "{run_id} not archived: its work is not retained; --force archives it anyway"
                );
            }
        }
        let answer = super::run_gesture::value(answer)?;
        let children = answer["archived_children"].as_array().map_or(0, Vec::len);
        let line = match children {
            0 => format!("{run_id} archived"),
            n => format!("{run_id} archived, with {n} child run(s)"),
        };
        said(&answer, json, &line);
        return Ok(());
    }
    let verdict = command(daemon, run_id, body)?;
    if json {
        print_json(&verdict);
    } else if verdict["retained"] == true {
        let runs = verdict["would_archive"].as_array().map_or(0, Vec::len);
        println!("{run_id} can be archived: nothing is lost ({runs} run(s))");
    } else {
        print!("{}", losses(run_id, &verdict));
    }
    Ok(())
}

/// What a `work_not_retained` body says archiving would lose: a line per
/// repository of each Run, then its commits and files.
fn losses(run_id: &str, body: &Value) -> String {
    let mut out = format!("{run_id}: archiving would lose work\n");
    for run in body["runs"].as_array().into_iter().flatten() {
        for repo in run["repos"].as_array().into_iter().flatten() {
            out.push_str(&format!(
                "  {}\t{}\t{}",
                run["run_id"].as_str().unwrap_or_default(),
                repo["repo"].as_str().unwrap_or_default(),
                repo["reason"].as_str().unwrap_or_default(),
            ));
            if let Some(runner) = repo["runner"].as_str() {
                // An unreachable Runner said nothing about its clone: the line
                // says what could not be done, not what the clone holds.
                let place = if repo["reason"] == "runner_unreachable" {
                    format!(": Runner {runner} unreachable, cannot read its clone")
                } else {
                    format!(" in the clone on Runner {runner}")
                };
                out.push_str(&place);
            }
            if repo["reason"] == "set_aside" {
                out.push_str(": only its resume point holds it");
            }
            if let Some(detail) = repo["detail"].as_str() {
                out.push_str(&format!(" ({detail})"));
            }
            out.push('\n');
            for commit in repo["commits"].as_array().into_iter().flatten() {
                let sha = commit["sha"].as_str().unwrap_or_default();
                out.push_str(&format!(
                    "    commit {} {}\n",
                    &sha[..sha.len().min(12)],
                    commit["subject"].as_str().unwrap_or_default()
                ));
            }
            for file in repo["files"].as_array().into_iter().flatten() {
                out.push_str(&format!("    file {}\n", file.as_str().unwrap_or_default()));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_losses_name_each_run_repository_commit_and_file() {
        let body = json!({
            "error": "work_not_retained",
            "runs": [{
                "run_id": "child",
                "repos": [{
                    "repo": "/repo",
                    "reason": "not_integrated",
                    "commits": [{ "sha": "0123456789abcdef", "subject": "add a" }],
                    "files": ["b.txt"],
                }, {
                    "repo": "/lib",
                    "reason": "unreadable",
                    "detail": "fork point unknown",
                    "commits": [],
                    "files": [],
                }],
            }],
        });
        assert_eq!(
            losses("parent", &body),
            "parent: archiving would lose work\n\
             \x20 child\t/repo\tnot_integrated\n\
             \x20   commit 0123456789ab add a\n\
             \x20   file b.txt\n\
             \x20 child\t/lib\tunreadable (fork point unknown)\n"
        );
    }

    #[test]
    fn a_repository_that_could_not_be_refreshed_says_so_on_its_line() {
        let body = json!({
            "error": "work_not_retained",
            "runs": [{
                "run_id": "r1",
                "repos": [{
                    "repo": "/repo",
                    "reason": "not_integrated",
                    "detail": "Could not refresh from the remote (offline). \
                               Verdict as of the last fetch, 2026-12-28 13:42 UTC.",
                    "commits": [{ "sha": "0123456789abcdef", "subject": "add a" }],
                    "files": [],
                }],
            }],
        });
        assert_eq!(
            losses("r1", &body),
            "r1: archiving would lose work\n\
             \x20 r1\t/repo\tnot_integrated (Could not refresh from the remote (offline). \
             Verdict as of the last fetch, 2026-12-28 13:42 UTC.)\n\
             \x20   commit 0123456789ab add a\n"
        );
    }

    #[test]
    fn the_losses_in_a_runners_clone_name_the_runner() {
        let body = json!({
            "error": "work_not_retained",
            "runs": [{
                "run_id": "r1",
                "repos": [{
                    "repo": "/repo",
                    "reason": "runner_clone",
                    "runner": "aws-1",
                    "commits": [],
                    "files": ["worktree/notes.txt"],
                }, {
                    "repo": "/repo",
                    "reason": "runner_unreachable",
                    "runner": "aws-2",
                    "detail": "cannot reach the Runner `aws-2`",
                    "commits": [],
                    "files": [],
                }],
            }],
        });
        assert_eq!(
            losses("r1", &body),
            "r1: archiving would lose work\n\
             \x20 r1\t/repo\trunner_clone in the clone on Runner aws-1\n\
             \x20   file worktree/notes.txt\n\
             \x20 r1\t/repo\trunner_unreachable: Runner aws-2 unreachable, cannot read its clone \
             (cannot reach the Runner `aws-2`)\n"
        );
    }

    #[test]
    fn the_losses_of_a_run_set_aside_say_that_only_its_resume_point_holds_them() {
        let repo = json!({
            "repo": "/repo",
            "reason": "set_aside",
            "commits": [],
            "files": ["worktree/notes.txt"],
        });
        let body = json!({ "runs": [{ "run_id": "r1", "repos": [repo] }] });
        assert_eq!(
            losses("r1", &body),
            "r1: archiving would lose work\n\
             \x20 r1\t/repo\tset_aside: only its resume point holds it\n\
             \x20   file worktree/notes.txt\n"
        );
    }
}
