use std::path::{Path, PathBuf};

use super::*;
use crate::domain::resume_point::resume_point_ref;

const BRANCH: &str = "pdo/run-r";

fn run(dir: &Path, args: &[&str]) -> String {
    git(dir, args, &[]).unwrap()
}

/// A bare remote holding the Run's branch, and a first clone of it.
struct Remote {
    _dir: tempfile::TempDir,
    url: String,
    root: PathBuf,
}

impl Remote {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let bare = dir.path().join("remote.git");
        run(
            dir.path(),
            &["init", "-q", "--bare", &bare.to_string_lossy()],
        );
        let remote = Self {
            url: bare.to_string_lossy().into_owned(),
            root: dir.path().to_path_buf(),
            _dir: dir,
        };
        let seed = remote.root.join("seed");
        run(
            &remote.root,
            &["init", "-q", "-b", BRANCH, &seed.to_string_lossy()],
        );
        identify(&seed);
        std::fs::write(seed.join(".gitignore"), "ignored.txt\n").unwrap();
        std::fs::write(seed.join("tracked.txt"), "v1\n").unwrap();
        std::fs::write(seed.join("gone.txt"), "deleted later\n").unwrap();
        std::fs::create_dir_all(seed.join(".pdo")).unwrap();
        std::fs::write(seed.join(".pdo/pipeline.yaml"), "v1\n").unwrap();
        run(&seed, &["add", "."]);
        run(&seed, &["commit", "-q", "-m", "init"]);
        run(&seed, &["push", "-q", &remote.url, BRANCH]);
        remote
    }

    /// Another Runner's clone of the Run's branch.
    fn clone(&self, name: &str) -> PathBuf {
        let dest = self.root.join(name);
        run(
            &self.root,
            &[
                "clone",
                "-q",
                "-b",
                BRANCH,
                &self.url,
                &dest.to_string_lossy(),
            ],
        );
        identify(&dest);
        dest
    }
}

fn identify(dir: &Path) {
    run(dir, &["config", "user.email", "t@example.com"]);
    run(dir, &["config", "user.name", "T"]);
    run(dir, &["config", "commit.gpgsign", "false"]);
}

fn status(dir: &Path) -> String {
    run(dir, &["status", "--porcelain", "--untracked-files=all"])
}

/// A node at work in `a`: a commit of its own, a tracked file changed, one
/// deleted, an untracked one, an ignored one, a tracked one of `.pdo` changed
/// and PDO's own artifacts.
fn work_in(a: &Path) {
    std::fs::write(a.join("committed.txt"), "by the agent\n").unwrap();
    run(a, &["add", "committed.txt"]);
    run(a, &["commit", "-q", "-m", "the agent's own commit"]);
    std::fs::write(a.join("tracked.txt"), "v2, not committed\n").unwrap();
    std::fs::remove_file(a.join("gone.txt")).unwrap();
    std::fs::write(a.join("untracked.txt"), "new\n").unwrap();
    std::fs::write(a.join("ignored.txt"), "left out\n").unwrap();
    std::fs::write(a.join(".pdo/pipeline.yaml"), "v2\n").unwrap();
    std::fs::create_dir_all(a.join(".pdo/artifacts")).unwrap();
    std::fs::write(a.join(".pdo/artifacts/out.md"), "pdo's own\n").unwrap();
}

#[test]
fn the_work_in_progress_is_committed_without_touching_the_worktree() {
    let remote = Remote::new();
    let a = remote.clone("a");
    work_in(&a);
    let (head, before) = (run(&a, &["rev-parse", "HEAD"]), status(&a));

    let commit = commit_work(&a, "resume point").unwrap();

    assert_eq!(run(&a, &["rev-parse", "HEAD"]), head, "the branch stays");
    assert_eq!(status(&a), before, "the index and the files stay");
    assert_eq!(run(&a, &["rev-parse", &format!("{commit}^")]), head);
    let files = run(&a, &["ls-tree", "-r", "--name-only", &commit]);
    let files: Vec<&str> = files.lines().collect();
    assert_eq!(
        files,
        vec![
            ".gitignore",
            ".pdo/pipeline.yaml",
            "committed.txt",
            "tracked.txt",
            "untracked.txt"
        ]
    );
    assert_eq!(
        run(&a, &["show", &format!("{commit}:tracked.txt")]),
        "v2, not committed"
    );
    assert_eq!(
        run(&a, &["show", &format!("{commit}:.pdo/pipeline.yaml")]),
        "v2"
    );
}

#[test]
fn another_clone_restores_the_newest_resume_point_that_carries_its_head() {
    let remote = Remote::new();
    let a = remote.clone("a");
    work_in(&a);
    let commit = commit_work(&a, "resume point").unwrap();
    let git_ref = resume_point_ref("r", "w", None);
    push(&a, &remote.url, &commit, &git_ref, &[]).unwrap();

    let b = remote.clone("b");
    let restored = restore(&b, &remote.url, std::slice::from_ref(&git_ref), &[]).unwrap();

    assert_eq!(restored.as_deref(), Some(commit.as_str()));
    assert_eq!(
        run(&b, &["rev-parse", "HEAD"]),
        run(&a, &["rev-parse", "HEAD"]),
        "the agent's own commit is on the branch again"
    );
    assert_eq!(
        std::fs::read_to_string(b.join("tracked.txt")).unwrap(),
        "v2, not committed\n"
    );
    assert!(!b.join("gone.txt").exists());
    assert!(!b.join("ignored.txt").exists(), "what git ignores is lost");
    let status = status(&b);
    let lines: Vec<&str> = status.lines().map(str::trim).collect();
    assert!(lines.contains(&"M tracked.txt"), "{status}");
    assert!(lines.contains(&"D gone.txt"), "{status}");
    assert!(
        lines.contains(&"?? untracked.txt"),
        "untracked again: {status}"
    );
}

#[test]
fn a_resume_point_older_than_the_last_delivery_is_left_alone() {
    let remote = Remote::new();
    let a = remote.clone("a");
    std::fs::write(a.join("untracked.txt"), "first turn\n").unwrap();
    let commit = commit_work(&a, "resume point").unwrap();
    let git_ref = resume_point_ref("r", "w", None);
    push(&a, &remote.url, &commit, &git_ref, &[]).unwrap();
    // A delivery after it: the branch moved past the Point de reprise.
    std::fs::write(a.join("untracked.txt"), "delivered\n").unwrap();
    run(&a, &["add", "untracked.txt"]);
    run(&a, &["commit", "-q", "-m", "delivered"]);
    run(&a, &["push", "-q", &remote.url, BRANCH]);

    let b = remote.clone("b");
    let unknown = resume_point_ref("r", "never-pushed", None);
    assert_eq!(
        restore(&b, &remote.url, &[git_ref, unknown], &[]).unwrap(),
        None
    );
    assert_eq!(
        std::fs::read_to_string(b.join("untracked.txt")).unwrap(),
        "delivered\n"
    );
    assert_eq!(status(&b), "");
}

#[test]
fn the_end_of_a_run_deletes_its_hidden_refs_and_no_other() {
    let remote = Remote::new();
    let a = remote.clone("a");
    let commit = commit_work(&a, "resume point").unwrap();
    for git_ref in [
        resume_point_ref("r", "w", None),
        resume_point_ref("r", "x", Some(1)),
        resume_point_ref("r2", "w", None),
    ] {
        push(&a, &remote.url, &commit, &git_ref, &[]).unwrap();
    }

    assert_eq!(delete_run(&a, &remote.url, "r", &[]).unwrap(), 2);

    let left = run(&a, &["ls-remote", &remote.url, "refs/pdo/*"]);
    assert!(left.contains("refs/pdo/runs/r2/w/shared"), "{left}");
    assert!(!left.contains("refs/pdo/runs/r/"), "{left}");
    assert_eq!(delete_run(&a, &remote.url, "r", &[]).unwrap(), 0);
}

/// `query` asked of the refs of the Run `r`, from the daemon's own clone.
fn held_by(remote: &Remote, daemon: &Path, query: &AsideQuery) -> (Vec<String>, Vec<String>) {
    let state = held_work(daemon, &remote.url, "r", query, &[]).unwrap();
    assert_eq!((state.more_files, &state.unreadable), (0, &None));
    let subjects = state.commits.into_iter().map(|c| c.subject);
    (state.files, subjects.collect())
}

#[test]
fn the_work_only_a_resume_point_holds_is_named_from_the_run_dir() {
    let remote = Remote::new();
    let (daemon, a) = (remote.clone("daemon"), remote.clone("a"));
    work_in(&a);
    let commit = commit_work(&a, "resume point").unwrap();
    let shared = resume_point_ref("r", "w", None);
    let isolated = resume_point_ref("r", "x", Some(2));
    push(&a, &remote.url, &commit, &shared, &[]).unwrap();
    let held = |refs: &[&String]| AsideQuery {
        held: refs.iter().map(|r| r.to_string()).collect(),
        ..AsideQuery::default()
    };
    let files = |folder: &str| {
        ["gone.txt", "tracked.txt", "untracked.txt"].map(|file| format!("{folder}{file}"))
    };
    let own = "the agent's own commit".to_string();

    let (named, commits) = held_by(&remote, &daemon, &held(&[&shared, &isolated]));
    assert_eq!(named, files("worktree/"), "never the Run's own .pdo/");
    assert_eq!(commits, [own]);
    push(&a, &remote.url, &commit, &isolated, &[]).unwrap();
    let (named, _) = held_by(&remote, &daemon, &held(&[&isolated]));
    assert_eq!(named, files("nodes/x/iter-2/"));

    // Pushed since, as the daemon knows: only the files are left to lose.
    let mut query = held(&[&shared]);
    query.pushed = vec![run(&a, &["rev-parse", "HEAD"])];
    assert_eq!(held_by(&remote, &daemon, &query).1, [""; 0]);
    // Of a Run without a Point de reprise there, nothing.
    let none = held(&[&resume_point_ref("r", "gone", None)]);
    assert_eq!(held_by(&remote, &daemon, &none), (vec![], vec![]));
    let nowhere = held_work(&daemon, "/nowhere.git", "r", &held(&[&shared]), &[]);
    assert!(nowhere.is_err(), "never read as clean");
}

#[test]
fn an_older_resume_point_of_the_worktree_counts_only_when_a_relaunch_would_restore_it() {
    let remote = Remote::new();
    let (daemon, a) = (remote.clone("daemon"), remote.clone("a"));
    std::fs::write(a.join("untracked.txt"), "first turn\n").unwrap();
    let commit = commit_work(&a, "resume point").unwrap();
    let git_ref = resume_point_ref("r", "w", None);
    push(&a, &remote.url, &commit, &git_ref, &[]).unwrap();
    let mut query = AsideQuery {
        worktree: vec![git_ref.clone()],
        head: Some(run(&a, &["rev-parse", "HEAD"])),
        ..AsideQuery::default()
    };
    assert_eq!(
        held_by(&remote, &daemon, &query).0,
        ["worktree/untracked.txt"]
    );
    // Delivered after it.
    run(&a, &["add", "untracked.txt"]);
    run(&a, &["commit", "-q", "-m", "delivered"]);
    run(&a, &["push", "-q", &remote.url, BRANCH]);
    run(&daemon, &["pull", "-q"]);
    query.head = Some(run(&a, &["rev-parse", "HEAD"]));
    assert_eq!(held_by(&remote, &daemon, &query), (vec![], vec![]));
    // What the last Mise de côté pushed counts all the same.
    query.held = std::mem::take(&mut query.worktree);
    assert_eq!(
        held_by(&remote, &daemon, &query).0,
        ["worktree/untracked.txt"]
    );
}

/// The daemon learns no push of an agent: its remote's branches say it.
#[test]
fn a_commit_the_agent_pushed_itself_is_held_by_the_branch_it_pushed() {
    let remote = Remote::new();
    let git_ref = resume_point_ref("r", "w", None);
    let query = AsideQuery {
        held: vec![git_ref.clone()],
        ..AsideQuery::default()
    };
    let (daemon, a) = (remote.clone("daemon"), remote.clone("a"));
    let refs = run(&daemon, &["for-each-ref"]);
    work_in(&a);
    let commit = commit_work(&a, "resume point").unwrap();
    push(&a, &remote.url, &commit, &git_ref, &[]).unwrap();
    assert_eq!(held_by(&remote, &daemon, &query).1.len(), 1);

    // Under another name than the Run's branch, moved on since.
    run(&a, &["push", "-q", &remote.url, "HEAD:refs/heads/topic"]);
    let b = remote.clone("b");
    run(&b, &["checkout", "-q", "topic"]);
    run(&b, &["commit", "-q", "--allow-empty", "-m", "moved on"]);
    run(&b, &["push", "-q", &remote.url, "topic"]);
    let (files, commits) = held_by(&remote, &daemon, &query);
    assert_eq!(commits, [""; 0]);
    assert_eq!(files.len(), 3, "what it did not commit is still named");

    // Another commit, never pushed, is named alone.
    run(&a, &["commit", "-q", "--allow-empty", "-m", "never pushed"]);
    let commit = commit_work(&a, "resume point").unwrap();
    push(&a, &remote.url, &commit, &git_ref, &[]).unwrap();
    assert_eq!(held_by(&remote, &daemon, &query).1, ["never pushed"]);
    assert_eq!(run(&daemon, &["for-each-ref"]), refs, "its refs stay");
    assert!(
        !daemon.join(".git/FETCH_HEAD").exists(),
        "nor its last fetch"
    );
}
