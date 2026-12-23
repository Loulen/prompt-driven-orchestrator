//! A Run on a real git repository: the gestures of a play that touch files and branches, and what git
//! sees after each one.
//!
//! The user's repository starts with one commit on `main`, `start`, that holds `kept.txt` and a
//! `.gitignore` for `*.log`.
//!
//! - `> build edits a.txt one` writes a file where the node works, `> build removes a.txt` deletes it;
//! - `> build commits fix it` commits all of its work itself, `> build stages` only adds it;
//! - `> build rebases` puts its branch on top of `main`, `> build merges` takes in the branch of the
//!   Run: its own side wins;
//! - `> build locks` leaves a lock in its index, `> build unlocks`;
//! - `> build loses its files` deletes the folder it works in;
//! - `> main gets a.txt one` is a commit of somebody else on `main`, `> main edits a.txt one` a change
//!   the user has not committed there;
//! - `> sessions sign as Alice` is an extension that gives every session its git identity;
//! - `> beside lib` gives the Run a second repository it may change, `> beside lib read-only` one it
//!   may not; `> build edits lib:a.txt one` writes there;
//! - `> show a.txt` reads a file in the worktree of the Run.
//!
//! A gesture is followed by the commits it brought to the branch of the Run, with their files, and
//! by their author when it is not the user. So is a commit on `main` that nobody told. Everywhere, a
//! commit is named by its message, in `<…>`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use pdo_workspace::adapters::git::worktrees::create_secondary_snapshot;
use pdo_workspace::domain::worktree_layout::{secondary_snapshot_in, sub_worktree_in};
use serde_json::{json, Value};

use crate::fakes::*;
use crate::graph_text::pipeline;
use crate::play::Play;

const USER: &str = "User";
const BRANCH: &str = "pdo/run-r1";

pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git").args(args).current_dir(dir).output();
    let out = out.unwrap();
    let said = String::from_utf8_lossy(&out.stdout).trim_end().to_string();
    let wrong = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "git {args:?}: {said}{wrong}");
    said
}

/// A repository with one commit.
fn repository(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.name", USER]);
    git(dir, &["config", "user.email", "user@example.com"]);
    git(dir, &["config", "commit.gpgsign", "false"]);
    std::fs::write(dir.join("kept.txt"), "kept\n").unwrap();
    std::fs::write(dir.join(".gitignore"), "*.log\n").unwrap();
    git(dir, &["add", "kept.txt", ".gitignore"]);
    git(dir, &["commit", "-q", "-m", "start"]);
}

fn write(file: PathBuf, text: &[&str]) {
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text.join(" ").replace('|', "\n") + "\n").unwrap();
}

/// `<message> by whom files`.
fn told_commit(repo: &Path, commit: &str) -> String {
    let of = |format: &str| git(repo, &["show", "-s", &format!("--format={format}"), commit]);
    let files = ["show", "--format=", "--name-status", "--first-parent", "-m"];
    let files = git(repo, &[&files[..], &[commit]].concat());
    let files = files.replace('\t', " ").replace('\n', ", ");
    let by = match (of("%an"), of("%cn")) {
        (author, committer) if author == USER && committer == USER => String::new(),
        (author, committer) if author == committer => format!(" by {author}"),
        (author, committer) => format!(" by {author}, committed by {committer}"),
    };
    let told = format!("<{}>{by} {files}", of("%s"));
    told.trim_end().to_string()
}

/// The branches, each with its last commit told.
pub struct Branches(Mutex<[(&'static str, String); 2]>);

impl Play {
    /// The Run `r1` of the pipeline `graph`, on a repository.
    pub async fn on_git(graph: &str) -> Play {
        let w = world();
        let repo = w.repo.path().to_path_buf();
        repository(&repo);
        let tree = worktree(&w, "r1");
        let tree = tree.to_str().unwrap();
        git(&repo, &["worktree", "add", "-q", "-b", BRANCH, tree]);
        seed_frozen(&w, "r1", &pipeline(graph).to_string()).await;
        let mut play = Play::of(w);
        let start = git(&repo, &["rev-parse", "HEAD"]);
        let branches = [(BRANCH, start.clone()), ("main", start)];
        play.branches = Some(Branches(branches.into()));
        play
    }

    /// Whether these words are a gesture on the files.
    pub async fn on_the_files(&self, words: &[&str]) -> Option<String> {
        let Branches(branches) = self.branches.as_ref()?;
        let repo = self.w.repo.path();
        match words {
            ["main", "edits", file, text @ ..] => write(repo.join(file), text),
            ["main", "gets", file, text @ ..] => {
                write(repo.join(file), text);
                git(repo, &["add", file]);
                git(repo, &["commit", "-q", "-m", &format!("main gets {file}")]);
                branches.lock().unwrap()[1].1 = git(repo, &["rev-parse", "main"]);
            }
            ["sessions", "sign", "as", name] => {
                let email = format!("{}@example.com", name.to_lowercase());
                *self.w.host.env.lock().unwrap() = [
                    ("GIT_AUTHOR_NAME", name.to_string()),
                    ("GIT_AUTHOR_EMAIL", email.clone()),
                    ("GIT_COMMITTER_NAME", name.to_string()),
                    ("GIT_COMMITTER_EMAIL", email),
                ]
                .map(|(key, value)| (key.to_string(), value))
                .into();
            }
            ["beside", name, access @ ..] => self.beside(name, !access.is_empty()).await,
            ["show", file] => {
                let text = std::fs::read_to_string(worktree(&self.w, "r1").join(file));
                let text = text.map(|text| text.trim_end().replace('\n', "|"));
                return Some(format!("  {}\n", text.as_deref().unwrap_or("no such file")));
            }
            [node, "edits", file, text @ ..] => write(self.file(node, file), text),
            [node, "removes", file] => std::fs::remove_file(self.file(node, file)).unwrap(),
            [node, "stages"] => {
                git(&self.place(node), &["add", "-A"]);
            }
            [node, "commits", message @ ..] => {
                let place = self.place(node);
                git(&place, &["add", "-A", "--", ".", ":(exclude).pdo"]);
                git(&place, &["commit", "-q", "-m", &message.join(" ")]);
            }
            // While it rebases, the side of the node is « theirs ».
            [node, "rebases"] => {
                git(&self.place(node), &["rebase", "-q", "-X", "theirs", "main"]);
            }
            [node, "merges"] => {
                let message = format!("{node} takes in the Run");
                let merge = ["merge", "-q", "-X", "ours", "-m", &message, BRANCH];
                git(&self.place(node), &merge);
            }
            [node, "locks"] => std::fs::write(self.lock_of(node), "").unwrap(),
            [node, "unlocks"] => std::fs::remove_file(self.lock_of(node)).unwrap(),
            [node, "loses", "its", "files"] => std::fs::remove_dir_all(self.place(node)).unwrap(),
            _ => return None,
        }
        Some(String::new())
    }

    fn run_dir(&self) -> PathBuf {
        worktree(&self.w, "r1").parent().unwrap().to_path_buf()
    }

    /// Where a node works.
    fn place(&self, node: &str) -> PathBuf {
        let own = sub_worktree_in(&self.run_dir(), node, self.lap(node));
        if own.exists() {
            own
        } else {
            worktree(&self.w, "r1")
        }
    }

    fn file(&self, node: &str, file: &str) -> PathBuf {
        match file.split_once(':') {
            Some((beside, file)) => secondary_snapshot_in(&self.run_dir(), beside).join(file),
            None => self.place(node).join(file),
        }
    }

    fn lock_of(&self, node: &str) -> PathBuf {
        let place = self.place(node);
        place.join(git(&place, &["rev-parse", "--git-path", "index.lock"]))
    }

    async fn beside(&self, name: &str, read_only: bool) {
        let repo = self.w.repo.path().join("beside").join(name);
        repository(&repo);
        let sha = git(&repo, &["rev-parse", "HEAD"]);
        let snapshot = secondary_snapshot_in(&self.run_dir(), name);
        create_secondary_snapshot(&repo, &snapshot, &sha).unwrap();
        let mut pins = json!(state(&self.w, "r1").target_repos);
        let pin = json!({"repo": repo, "alias": name, "sha": sha, "read_only": read_only});
        pins.as_array_mut().unwrap().push(pin);
        let edited = json!({ "target_repos": pins });
        self.event("r1", "run_repos_edited", None, edited).await;
    }

    /// The commits the branches gained since they were last told.
    pub fn delivered(&self) -> String {
        let Some(Branches(branches)) = &self.branches else {
            return String::new();
        };
        let repo = self.w.repo.path();
        let mut told = String::new();
        for (branch, tip) in branches.lock().unwrap().iter_mut() {
            let now = git(repo, &["rev-parse", branch]);
            let gained = format!("{tip}..{now}");
            let commits = ["log", "--reverse", "--topo-order", "--format=%H", &gained];
            for commit in git(repo, &commits).lines() {
                told += &format!("  {branch}: {}\n", told_commit(repo, commit));
            }
            *tip = now;
        }
        // The end of a node its Runner told, and that nobody dealt with.
        for owed in self.w.runs.runner().unacknowledged() {
            told += &format!("  (still owed: {owed:?})\n");
        }
        told
    }

    /// The commits named by their message, the paths from the repository.
    pub fn in_words(&self, told: &str) -> String {
        if self.branches.is_none() {
            return told.to_string();
        }
        let repo = self.w.repo.path();
        let beside = std::fs::read_dir(repo.join("beside")).into_iter().flatten();
        let repos = beside.map(|entry| entry.unwrap().path());
        let mut told = told.to_string();
        for repo in repos.chain([repo.to_path_buf()]) {
            // A merge comes before the commit its message names.
            let commits = git(&repo, &["log", "--all", "--topo-order", "--format=%H %s"]);
            for (sha, subject) in commits.lines().map(|line| line.split_once(' ').unwrap()) {
                let name = format!("<{subject}>");
                told = told.replace(sha, &name).replace(&sha[..7], &name);
            }
        }
        // The advice that follows a lock is not the same in every version of git.
        let mut parts = told.split("File exists.");
        let mut out = parts.next().unwrap().to_string();
        for part in parts {
            out += "File exists.";
            out += &part[part.find('"').unwrap_or_default()..];
        }
        out.replace(repo.to_str().unwrap(), "<repo>")
    }

    /// What git printed about a conflict, without what changes from one version to the next.
    pub fn conflicts_only(payload: &mut Value) {
        let said = payload.get("detail").and_then(Value::as_str);
        if let Some(said) = said.map(str::to_string) {
            let lines: Vec<_> = said.lines().filter(|l| l.starts_with("CONFLICT")).collect();
            payload["detail"] = json!(lines);
        }
    }
}
