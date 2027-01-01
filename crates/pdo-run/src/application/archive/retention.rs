//! The **Travail retenu** of the Runs an archive would tear down, read in git
//! before anything is touched (ADR draft-archiver-verifie-que-le-travail-est-
//! retenu): for each Run, its primary (its branch, its worktree and the
//! sub-worktrees of its isolated nodes) and each writable secondary (its
//! snapshot). The verdict is [`crate::domain::retained_work`]'s.

use std::path::{Path, PathBuf};

use pdo_runner::application::reads::Integration;
use pdo_runner::application::Runner;
use pdo_workspace::domain::worktree_layout::secondary_snapshot_in;

use crate::application::paths::{effective_repo_root, run_dir, run_worktree};
use crate::domain::merge_state::{merge_subjects, LiveHead, MergeSubject};
use crate::domain::retained_work::{
    is_archived_branch, repo_loss, LossReason, LostCommit, RepoFacts, RepoLoss, RunLoss,
};
use crate::domain::state::RunState;
use crate::Runs;

/// Where a line of work of the Run has its head.
enum HeadAt {
    /// A branch of the repository (the Run's `pdo/run-<id>`).
    Branch(String),
    /// The `HEAD` of a worktree of its own: a secondary's snapshot, an
    /// isolated node's sub-worktree.
    Worktree(PathBuf),
}

/// One line of work of a Run an archive deletes, and the worktree whose
/// uncommitted files it deletes with it.
struct Line {
    subject: MergeSubject,
    head: HeadAt,
    worktree: PathBuf,
    /// Its files are shown under this prefix (a sub-worktree's, from the run
    /// dir); empty for the worktree of the repository itself.
    prefix: String,
    /// The branch whose verdict covers this line when it holds its head: an
    /// isolated node merged back into the Run's branch, checked as that
    /// branch is.
    covered_by: Option<String>,
}

/// What archiving `runs` together would lose, by Run, those whose work is
/// retained left out: in the daemon's repositories, in the clone of a
/// provided Runner ([`super::runner_clone`]), and in the Points de reprise of
/// a Run set aside ([`super::work_aside`]). Empty: every work is retained.
/// Costly (git, a fetch, a Runner's answer, a remote's): from a route or a task.
pub(super) async fn losses(state: &Runs, runs: &[&RunState]) -> Vec<RunLoss> {
    let (mut losses, mut elsewhere, aside) = tokio::join!(
        // Boxed: its future must not weigh on the stack of the archive's
        // callers (a debug build's small one).
        Box::pin(super::refresh::refreshed_losses(state, runs)),
        super::runner_clone::clone_losses(state, runs),
        super::work_aside::aside_losses(state, runs)
    );
    for (run_id, loss) in aside {
        // Placed again and its work already back there: said once.
        if !elsewhere.iter().any(|(told, _)| *told == run_id) {
            elsewhere.push((run_id, loss));
        }
    }
    for (run_id, loss) in elsewhere {
        match losses.iter_mut().find(|run| run.run_id == run_id) {
            Some(run) => run.repos.push(loss),
            None => losses.push(RunLoss {
                run_id,
                repos: vec![loss],
            }),
        }
    }
    losses
}

/// What archiving `runs` would lose in the daemon's repositories, as their
/// refs are now.
pub(super) async fn repository_losses(state: &Runs, runs: &[&RunState]) -> Vec<RunLoss> {
    let archived: Vec<String> = runs.iter().map(|run| run.run_id.clone()).collect();
    let plans: Vec<(String, Vec<Vec<Line>>)> = runs
        .iter()
        .map(|run| (run.run_id.clone(), repositories(state, run)))
        .collect();
    let runner = state.runner.runner().clone();
    let ids = archived.clone();
    tokio::task::spawn_blocking(move || {
        let archived: Vec<&str> = ids.iter().map(String::as_str).collect();
        plans
            .into_iter()
            .filter_map(|(run_id, repos)| {
                let repos: Vec<_> = repos
                    .into_iter()
                    .filter_map(|lines| repo_loss(repo_facts(runner.as_ref(), lines, &archived)))
                    .collect();
                (!repos.is_empty()).then_some(RunLoss { run_id, repos })
            })
            .collect()
    })
    .await
    .unwrap_or_else(|e| {
        // The read itself crashed: nothing is known, so nothing is retained.
        unreadable_runs(&archived, &format!("the check of the work crashed: {e}"))
    })
}

fn unreadable_runs(runs: &[String], detail: &str) -> Vec<RunLoss> {
    runs.iter()
        .map(|run_id| RunLoss {
            run_id: run_id.clone(),
            repos: vec![RepoLoss {
                repo: String::new(),
                reason: LossReason::Unreadable,
                commits: Vec::new(),
                files: Vec::new(),
                detail: Some(detail.to_string()),
                runner: None,
            }],
        })
        .collect()
}

/// The repositories of `run` an archive would clean, each as its lines of
/// work: none for a Run sans dépôt.
fn repositories(state: &Runs, run: &RunState) -> Vec<Vec<Line>> {
    let primary = effective_repo_root(state, run);
    let run_dir = run_dir(state, run);
    let shared = run_worktree(state, run);
    merge_subjects(run, &[], &primary.to_string_lossy())
        .into_iter()
        .map(|subject| match &subject.live {
            LiveHead::Branch(branch) => {
                let mut lines = vec![Line {
                    head: HeadAt::Branch(branch.clone()),
                    worktree: shared.clone(),
                    prefix: String::new(),
                    covered_by: None,
                    subject: subject.clone(),
                }];
                lines.extend(
                    sub_worktrees(&run_dir)
                        .into_iter()
                        .map(|(dir, prefix)| Line {
                            head: HeadAt::Worktree(dir.clone()),
                            worktree: dir,
                            prefix,
                            covered_by: Some(format!("refs/heads/{branch}")),
                            subject: subject.clone(),
                        }),
                );
                lines
            }
            LiveHead::Snapshot(alias) => {
                let snapshot = secondary_snapshot_in(&run_dir, alias);
                vec![Line {
                    head: HeadAt::Worktree(snapshot.clone()),
                    worktree: snapshot,
                    prefix: String::new(),
                    covered_by: None,
                    subject,
                }]
            }
        })
        .collect()
}

/// The sub-worktrees of the Run's isolated nodes still on disk
/// (`<run dir>/nodes/<node>/iter-<n>`), with their path from the run dir.
/// Disk-driven, as the teardown that removes them.
fn sub_worktrees(run_dir: &Path) -> Vec<(PathBuf, String)> {
    let nodes = run_dir.join("nodes");
    let mut found = Vec::new();
    for node in std::fs::read_dir(&nodes).into_iter().flatten().flatten() {
        for iter in std::fs::read_dir(node.path())
            .into_iter()
            .flatten()
            .flatten()
        {
            let dir = iter.path();
            if is_own_worktree(&dir) {
                let prefix = format!(
                    "nodes/{}/{}/",
                    node.file_name().to_string_lossy(),
                    iter.file_name().to_string_lossy()
                );
                found.push((dir, prefix));
            }
        }
    }
    found.sort();
    found
}

/// A folder with its own `.git`: a worktree. Without, it is none (never
/// created, half removed), and git asked there would read the repository
/// around it.
fn is_own_worktree(dir: &Path) -> bool {
    dir.join(".git").exists()
}

/// What git says of one repository of a Run, its lines of work together.
fn repo_facts(git: &dyn Runner, lines: Vec<Line>, archived: &[&str]) -> RepoFacts {
    let mut facts = RepoFacts {
        repo: lines
            .first()
            .map(|l| l.subject.repo.clone())
            .unwrap_or_default(),
        ..RepoFacts::default()
    };
    for line in lines {
        line_facts(git, &line, archived, &mut facts);
    }
    facts
}

fn line_facts(git: &dyn Runner, line: &Line, archived: &[&str], facts: &mut RepoFacts) {
    let repo = PathBuf::from(&line.subject.repo);
    // A repository gone took the Run's branch with it: no commit is left to
    // lose there; a worktree of its own still counts below.
    if repo.is_dir() {
        match lost_commits(git, &repo, line, archived) {
            Ok(commits) => {
                for commit in commits {
                    if !facts.commits.iter().any(|c| c.sha == commit.sha) {
                        facts.commits.push(commit);
                    }
                }
            }
            Err(why) => {
                facts.unreadable.get_or_insert(why);
            }
        }
    }
    if is_own_worktree(&line.worktree) {
        match git.uncommitted_paths(&line.worktree) {
            Ok(files) => facts
                .files
                .extend(files.into_iter().map(|f| format!("{}{f}", line.prefix))),
            Err(why) => {
                facts.unreadable.get_or_insert(format!(
                    "uncommitted files of {} unreadable: {}",
                    line.worktree.display(),
                    why.trim()
                ));
            }
        }
    }
}

/// The commits of a line in `repo` no other branch holds and its source
/// (local, else the branch its upstream tracks) did not integrate; empty
/// when it has none.
fn lost_commits(
    git: &dyn Runner,
    repo: &Path,
    line: &Line,
    archived: &[&str],
) -> Result<Vec<LostCommit>, String> {
    let Some(head) = head(git, repo, line)? else {
        return Ok(Vec::new());
    };
    let source = line
        .subject
        .source_branch
        .clone()
        .unwrap_or_else(|| git.current_branch(repo).unwrap_or_else(|| "HEAD".into()));
    let fork = match &line.subject.fork {
        Some(fork) => fork.clone(),
        None => git
            .merge_base(repo, &head, &source)
            .ok_or_else(|| "the Run's fork point is unknown".to_string())?,
    };
    let commits = git.commits_between(repo, &fork, &head)?;
    if commits.is_empty() {
        return Ok(Vec::new());
    }
    let held = git.refs_containing(repo, &head)?.iter().any(|refname| {
        !is_archived_branch(refname, archived) || line.covered_by.as_deref() == Some(refname)
    });
    if held {
        return Ok(Vec::new());
    }
    let local = git.integration(repo, &fork, &head, &source);
    if matches!(local, Ok(Integration::NotIntegrated) | Err(_)) {
        // Merged on the remote, the local source lagging behind or deleted.
        if let Some(upstream) = git.upstream_of(repo, &source) {
            if let Ok(Integration::Integrated { .. }) =
                git.integration(repo, &fork, &head, &upstream)
            {
                return Ok(Vec::new());
            }
        }
    }
    match local? {
        Integration::NoCommits | Integration::Integrated { .. } => Ok(Vec::new()),
        Integration::NotIntegrated => {
            // A sub-worktree loses only what the Run's branch does not hold:
            // the rest is listed with that branch.
            let commits = match &line.covered_by {
                Some(branch) if git.ref_exists(repo, branch) => {
                    git.commits_between(repo, branch, &head)?
                }
                _ => commits,
            };
            Ok(commits
                .into_iter()
                .map(|(sha, subject)| LostCommit { sha, subject })
                .collect())
        }
    }
}

/// The line's head in `repo`: its branch, its worktree's `HEAD`; `None` when
/// they are gone.
fn head(git: &dyn Runner, repo: &Path, line: &Line) -> Result<Option<String>, String> {
    match &line.head {
        HeadAt::Branch(branch) => {
            let full = format!("refs/heads/{branch}");
            if !git.ref_exists(repo, &full) {
                return Ok(None);
            }
            git.rev_parse(repo, &full)
                .map(Some)
                .ok_or_else(|| format!("branch {branch} unreadable"))
        }
        HeadAt::Worktree(dir) if is_own_worktree(dir) => git
            .rev_parse(dir, "HEAD")
            .map(Some)
            .ok_or_else(|| format!("{} has no readable HEAD", dir.display())),
        HeadAt::Worktree(_) => Ok(None),
    }
}
