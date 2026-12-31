//! The address of a repository whose URL the git settings of the daemon's
//! machine rewrite, for a Run on a Runner an extension provides:
//!
//! - `git_env` is told the address as written and the rewritten one apart, for
//!   the fetch, the push and the clone; `url` stays the one git is given;
//! - the Runner clones the written address, which its own settings resolve;
//! - with the variables of the extension undoing the rewriting, every
//!   operation of the daemon goes to the written address; without any, the
//!   machine's settings apply;
//! - a push that `pushInsteadOf` sends elsewhere than its `pushurl` says so;
//! - the clone, which `pushInsteadOf` leaves alone, says nothing of it.
//!
//! The rewriting is written in the repository's own configuration, never in
//! the machine's `~/.gitconfig`.

use std::path::Path;
use std::time::Duration;

use pdo_extension_api::{GitAddress, GitOperation, GitOperationKind, NodeEnv};
use serde_json::Value;

use crate::common::flow::git;
use crate::provided_runner::{create_run, fixture, runner_worktree, script, wait_for, Fixture};
use crate::test_extension::runners::RUNNER;

/// What the repository's `origin` says.
const WRITTEN: &str = "https://git.example.test/acme/app.git";

async fn ended(f: &Fixture, run_id: &str) -> Value {
    let ended = |r: &Value| r["status"] == "completed" || r["status"] == "failed";
    let limit = Duration::from_secs(90);
    wait_for(&f.daemon, run_id, "the Run to end", limit, ended).await
}

fn bare(repo: &Path) -> String {
    repo.join("remote.git").to_string_lossy().into_owned()
}

fn of_kind(asked: &[GitOperation], kind: GitOperationKind) -> Vec<&GitOperation> {
    asked.iter().filter(|op| op.kind == kind).collect()
}

#[tokio::test]
async fn the_runner_clones_the_written_address_and_the_extension_is_told_both() {
    let f = fixture([script("a"), script("b")], |setup| {
        // The Runner's machine has its own way to that host.
        let remote = setup.home.parent().unwrap().join("remote.git");
        std::fs::create_dir_all(&setup.home).unwrap();
        std::fs::write(
            setup.home.join(".gitconfig"),
            format!(
                "[user]\n\temail = runner@example.com\n\tname = Runner\n\
                 [url \"{}\"]\n\tinsteadOf = {WRITTEN}\n",
                remote.display()
            ),
        )
        .unwrap();
    })
    .await;
    let repo = f.daemon.repo_root();
    let bare = bare(repo);
    git(repo, &["remote", "set-url", "origin", WRITTEN]);
    git(repo, &["config", &format!("url.{bare}.insteadOf"), WRITTEN]);

    let run_id = create_run(&f.daemon).await;
    let run = ended(&f, &run_id).await;
    assert_eq!(run["status"], "completed", "{run:#}");
    assert_eq!(run["runner"], RUNNER, "{run:#}");

    let address = GitAddress::new(WRITTEN).rewritten_to(&bare);
    let asked = f.control.launch.git_asks();
    for operation in &asked {
        assert_eq!(operation.address.as_ref(), Some(&address), "{asked:#?}");
        assert!(operation.other_addresses.is_empty(), "{asked:#?}");
    }
    // The fetch of the creation, the push of the branch, what the Runner
    // pushed: the daemon's git, which the machine's settings send there.
    let fetches = of_kind(&asked, GitOperationKind::Fetch);
    assert!(fetches.len() >= 3, "{asked:#?}");
    assert!(fetches.iter().all(|op| op.url == bare), "{asked:#?}");
    // The clone is the Runner's.
    let clones = of_kind(&asked, GitOperationKind::Clone);
    assert_eq!(clones.len(), 1, "{asked:#?}");
    assert_eq!(clones[0].url, WRITTEN);
    let clone = runner_worktree(&f.daemon, &run_id).await;
    let url = git(&clone, &["config", "--get", "remote.origin.url"]);
    assert_eq!(url, WRITTEN);
}

#[tokio::test]
async fn the_variables_of_the_extension_undo_the_rewriting_for_every_operation() {
    let f = fixture([script("a"), script("b")], |_| {}).await;
    let repo = f.daemon.repo_root();
    let written = bare(repo);
    // A rewriting nothing answers at.
    let nowhere = format!("url.{}/nowhere/.insteadOf", repo.display());
    let prefix = format!("{}/", repo.display());
    git(repo, &["config", &nowhere, &prefix]);
    f.control.launch.set_git_env(
        "local_operator",
        NodeEnv::from([
            ("GIT_CONFIG_COUNT".into(), "1".into()),
            (
                "GIT_CONFIG_KEY_0".into(),
                format!("url.{written}.insteadOf"),
            ),
            ("GIT_CONFIG_VALUE_0".into(), written.clone()),
        ]),
        None,
    );

    let run_id = create_run(&f.daemon).await;
    let run = ended(&f, &run_id).await;
    assert_eq!(run["status"], "completed", "{run:#}");
    assert!(run["source_fetch_error"].is_null(), "{run:#}");
    let pushed = git(
        Path::new(&written),
        &["log", "--format=%s", &format!("pdo/run-{run_id}")],
    );
    assert!(pushed.lines().count() >= 3, "both nodes pushed: {pushed}");

    // Without them, the machine's settings apply: nothing answers there.
    let none = NodeEnv::new();
    f.control.launch.set_git_env("local_operator", none, None);
    let run_id = create_run(&f.daemon).await;
    let run = ended(&f, &run_id).await;
    assert_eq!(run["status"], "failed", "{run:#}");
    let reason = run["failure_reason"].as_str().unwrap_or_default();
    assert!(reason.contains("/nowhere/remote.git"), "{run:#}");
}

/// git spares a remote's own `pushurl` its `pushInsteadOf`, but the daemon
/// pushes by URL: the branch goes where the setting says, and the extension
/// is told so.
#[tokio::test]
async fn a_push_sent_elsewhere_than_its_pushurl_says_where_it_goes() {
    let f = fixture([script("a"), script("b")], |_| {}).await;
    let repo = f.daemon.repo_root();
    let written = bare(repo);
    // The same repository by another path: the Runner clones the written one.
    let elsewhere = tempfile::tempdir().unwrap();
    let mirror = elsewhere.path().join("mirror");
    std::os::unix::fs::symlink(repo, &mirror).unwrap();
    let rule = format!("url.{}/.pushInsteadOf", mirror.display());
    git(repo, &["config", "remote.origin.pushurl", &written]);
    git(repo, &["config", &rule, &format!("{}/", repo.display())]);

    let run_id = create_run(&f.daemon).await;
    let run = ended(&f, &run_id).await;
    assert_eq!(run["status"], "completed", "{run:#}");

    let asked = f.control.launch.git_asks();
    let there = GitAddress::new(&written).rewritten_to(bare(&mirror));
    // The push of the creation; the end of the Run deletes its hidden refs.
    let pushed = asked.iter().any(|op| op.address.as_ref() == Some(&there));
    assert!(pushed, "{asked:#?}");
    // What an extension of an earlier contract reads.
    assert!(asked.iter().all(|op| op.url == written), "{asked:#?}");
    let others = asked
        .iter()
        .filter(|op| op.address.as_ref() != Some(&there));
    for operation in others {
        let address = operation.address.as_ref();
        assert_eq!(address, Some(&GitAddress::new(&written)), "{asked:#?}");
    }
}

/// `pushInsteadOf` alone: the branch is pushed where the setting says, but a
/// clone of the written address is a read, which it leaves alone.
#[tokio::test]
async fn a_clone_is_not_said_rewritten_by_a_setting_for_pushes() {
    let f = fixture([script("a"), script("b")], |_| {}).await;
    let repo = f.daemon.repo_root();
    let written = bare(repo);
    // The same repository by another path.
    let elsewhere = tempfile::tempdir().unwrap();
    let mirror = elsewhere.path().join("mirror");
    std::os::unix::fs::symlink(repo, &mirror).unwrap();
    let rule = format!("url.{}/.pushInsteadOf", mirror.display());
    git(repo, &["config", &rule, &format!("{}/", repo.display())]);

    let run_id = create_run(&f.daemon).await;
    let run = ended(&f, &run_id).await;
    assert_eq!(run["status"], "completed", "{run:#}");

    let asked = f.control.launch.git_asks();
    let clones = of_kind(&asked, GitOperationKind::Clone);
    assert_eq!(clones.len(), 1, "{asked:#?}");
    assert_eq!(clones[0].url, written);
    let address = clones[0].address.as_ref();
    assert_eq!(address, Some(&GitAddress::new(&written)), "{asked:#?}");
    let there = GitAddress::new(&written).rewritten_to(bare(&mirror));
    let pushed = asked.iter().any(|op| op.address.as_ref() == Some(&there));
    assert!(pushed, "{asked:#?}");
}
