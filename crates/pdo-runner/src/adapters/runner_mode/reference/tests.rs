use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use pdo_extension_api::ReferenceRepos;

use super::*;
use crate::adapters::files;

fn git(dir: &Path, args: &[&str]) -> String {
    files::git(dir, args, &[]).unwrap()
}

/// An `origin` with one commit on `main`.
fn origin(dir: &Path) -> PathBuf {
    let origin = dir.join("origin");
    std::fs::create_dir_all(&origin).unwrap();
    git(&origin, &["init", "--quiet", "-b", "main"]);
    git(&origin, &["config", "user.email", "t@t"]);
    git(&origin, &["config", "user.name", "t"]);
    commit(&origin, "a.txt", "one");
    origin
}

fn commit(repo: &Path, file: &str, text: &str) -> String {
    std::fs::write(repo.join(file), text).unwrap();
    git(repo, &["add", "."]);
    git(repo, &["commit", "--quiet", "-m", text]);
    git(repo, &["rev-parse", "HEAD"])
}

fn checkout_main(dest: &Path) -> anyhow::Result<()> {
    files::git(
        dest,
        &["checkout", "--quiet", "-B", "main", "origin/main"],
        &[],
    )
    .map(|_| ())
}

fn store(root: &Path) -> ReferenceStore {
    ReferenceStore::new(root, ReferenceRepos::DEFAULT)
}

/// The Run's credentials of someone the `origin` refuses: its URL leads
/// nowhere for them.
fn refused_env(url: &str, dir: &Path) -> Vec<(String, String)> {
    vec![
        ("GIT_CONFIG_COUNT".into(), "1".into()),
        (
            "GIT_CONFIG_KEY_0".into(),
            format!("url.{}.insteadOf", dir.join("nowhere").display()),
        ),
        ("GIT_CONFIG_VALUE_0".into(), url.into()),
    ]
}

#[test]
fn the_first_clone_creates_the_reference_and_the_second_fetches_what_changed() {
    let dir = tempfile::tempdir().unwrap();
    let origin = origin(dir.path());
    let url = origin.to_string_lossy().to_string();
    let store = store(&dir.path().join("root"));

    let first = dir.path().join("root/run-1/repo");
    assert_eq!(
        store
            .clone_through(&url, &first, &[], &checkout_main)
            .unwrap(),
        Served::Created
    );
    assert!(first.join("a.txt").exists());

    let head = commit(&origin, "b.txt", "two");
    let second = dir.path().join("root/run-2/repo");
    assert_eq!(
        store
            .clone_through(&url, &second, &[], &checkout_main)
            .unwrap(),
        Served::Fetched
    );
    assert_eq!(git(&second, &["rev-parse", "HEAD"]), head);
    // The clone pushes and fetches to the real `origin`, not the reference.
    assert_eq!(git(&second, &["remote", "get-url", "origin"]), url);
    let kept: Vec<_> = std::fs::read_dir(dir.path().join("root").join(REFERENCE_DIR))
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "git"))
        .collect();
    assert_eq!(kept.len(), 1, "one Dépôt de référence per origin");
    assert!(dir
        .path()
        .join("root")
        .join(REFERENCE_DIR)
        .join("CACHEDIR.TAG")
        .exists());
}

#[test]
fn someone_the_origin_refuses_gets_nothing_from_a_reference_another_run_filled() {
    let dir = tempfile::tempdir().unwrap();
    let origin = origin(dir.path());
    let url = origin.to_string_lossy().to_string();
    let store = store(&dir.path().join("root"));
    store
        .clone_through(
            &url,
            &dir.path().join("root/run-1/repo"),
            &[],
            &checkout_main,
        )
        .unwrap();

    let dest = dir.path().join("root/run-2/repo");
    let err = store
        .clone_through(&url, &dest, &refused_env(&url, dir.path()), &checkout_main)
        .unwrap_err();
    assert!(
        format!("{err:#}").contains("check the access to"),
        "{err:#}"
    );
    assert!(!dest.exists(), "nothing was served");
}

#[test]
fn a_damaged_reference_is_made_again() {
    let dir = tempfile::tempdir().unwrap();
    let origin = origin(dir.path());
    let url = origin.to_string_lossy().to_string();
    let store = store(&dir.path().join("root"));
    store
        .clone_through(
            &url,
            &dir.path().join("root/run-1/repo"),
            &[],
            &checkout_main,
        )
        .unwrap();
    let (_, repo, _) = store.paths(&url);
    std::fs::remove_dir_all(repo.join("objects")).unwrap();
    std::fs::write(repo.join("HEAD"), "garbage").unwrap();

    let dest = dir.path().join("root/run-2/repo");
    assert_eq!(
        store
            .clone_through(&url, &dest, &[], &checkout_main)
            .unwrap(),
        Served::Recreated
    );
    assert!(dest.join("a.txt").exists());
}

#[test]
fn two_runs_of_one_repository_at_once_do_not_tread_on_each_other() {
    let dir = tempfile::tempdir().unwrap();
    let origin = origin(dir.path());
    let url = origin.to_string_lossy().to_string();
    let store = Arc::new(store(&dir.path().join("root")));
    let clones: Vec<_> = (0..4)
        .map(|i| {
            let store = store.clone();
            let url = url.clone();
            let dest = dir.path().join(format!("root/run-{i}/repo"));
            std::thread::spawn(move || store.clone_through(&url, &dest, &[], &checkout_main))
        })
        .collect();
    let mut served: Vec<Served> = clones
        .into_iter()
        .map(|c| c.join().unwrap().unwrap())
        .collect();
    served.sort_by_key(|s| s.as_str());
    assert_eq!(served.iter().filter(|s| **s == Served::Created).count(), 1);
    assert_eq!(served.iter().filter(|s| **s == Served::Fetched).count(), 3);
    for i in 0..4 {
        assert!(dir.path().join(format!("root/run-{i}/repo/a.txt")).exists());
    }
}

/// Another `origin`, its Dépôt de référence made.
fn kept_for(store: &ReferenceStore, dir: &Path, name: &str) -> PathBuf {
    let origin = {
        let o = dir.join(name);
        std::fs::create_dir_all(&o).unwrap();
        git(&o, &["init", "--quiet", "-b", "main"]);
        git(&o, &["config", "user.email", "t@t"]);
        git(&o, &["config", "user.name", "t"]);
        commit(&o, "x.txt", name);
        o
    };
    let url = origin.to_string_lossy().to_string();
    store
        .clone_through(
            &url,
            &dir.join(format!("clones/{name}")),
            &[],
            &checkout_main,
        )
        .unwrap();
    store.paths(&url).1
}

/// The Dépôt de référence `repo` last served `age` ago.
fn aged(repo: &Path, age: Duration) {
    File::options()
        .write(true)
        .open(repo.join(LAST_USED))
        .unwrap()
        .set_modified(SystemTime::now() - age)
        .unwrap();
}

#[test]
fn one_unused_for_longer_than_the_age_is_removed_unless_a_clone_holds_it() {
    let dir = tempfile::tempdir().unwrap();
    let store = ReferenceStore::new(
        &dir.path().join("root"),
        ReferenceRepos::bounded(u64::MAX, Duration::from_secs(3600)),
    );
    let old = kept_for(&store, dir.path(), "old");
    let held = kept_for(&store, dir.path(), "held");
    let recent = kept_for(&store, dir.path(), "recent");
    aged(&old, Duration::from_secs(7200));
    aged(&held, Duration::from_secs(7200));
    aged(&recent, Duration::from_secs(60));
    let lock = open_lock(&held.with_extension("lock")).unwrap();
    lock.lock().unwrap();

    store.sweep(SystemTime::now());

    assert!(!old.exists(), "expired");
    assert!(held.exists(), "in use: kept");
    assert!(recent.exists());
}

#[test]
fn past_the_size_bound_the_least_recently_used_go_first() {
    let dir = tempfile::tempdir().unwrap();
    let probe = ReferenceStore::new(&dir.path().join("probe"), ReferenceRepos::DEFAULT);
    let one = size_of(&kept_for(&probe, dir.path(), "probe"));
    let store = ReferenceStore::new(
        &dir.path().join("root"),
        ReferenceRepos::bounded(one * 2 + one / 2, Duration::from_secs(86_400)),
    );
    let oldest = kept_for(&store, dir.path(), "r1");
    let middle = kept_for(&store, dir.path(), "r2");
    aged(&oldest, Duration::from_secs(300));
    aged(&middle, Duration::from_secs(200));
    // The third one served last: the bound is enforced as it is made.
    let newest = kept_for(&store, dir.path(), "r3");

    assert!(!oldest.exists(), "the least recently used went");
    assert!(middle.exists() && newest.exists());
}

#[test]
fn off_no_reference_stays_on_the_runner() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root");
    let on = store(&root);
    let origin = origin(dir.path());
    on.clone_through(
        &origin.to_string_lossy(),
        &root.join("run-1/repo"),
        &[],
        &checkout_main,
    )
    .unwrap();
    assert!(root.join(REFERENCE_DIR).exists());

    let off = ReferenceStore::new(&root, ReferenceRepos::off());
    assert!(!off.enabled());
    assert!(!root.join(REFERENCE_DIR).exists());
}

#[test]
fn the_name_of_a_reference_leaves_the_credentials_out_and_keeps_origins_apart() {
    let with_token = key_of("https://x-access-token:s3cret@example.org/team/app.git");
    assert!(!with_token.contains("s3cret"), "{with_token}");
    assert!(
        with_token.starts_with("example.org-team-app-"),
        "{with_token}"
    );
    assert_eq!(with_token, key_of("https://example.org/team/app/"));
    assert_ne!(with_token, key_of("https://example.org/team/other.git"));
    assert_eq!(
        redact("https://user:pw@example.org/a/b.git"),
        "https://example.org/a/b.git"
    );
    assert_eq!(redact("git@example.org:a/b.git"), "git@example.org:a/b.git");
}

#[test]
fn a_run_whose_branch_the_origin_lacks_fails_and_leaves_the_reference_sound() {
    let dir = tempfile::tempdir().unwrap();
    let origin = origin(dir.path());
    let url = origin.to_string_lossy().to_string();
    let store = store(&dir.path().join("root"));
    store
        .clone_through(
            &url,
            &dir.path().join("root/run-1/repo"),
            &[],
            &checkout_main,
        )
        .unwrap();
    let (_, repo, _) = store.paths(&url);
    let missing =
        |dest: &Path| files::git(dest, &["checkout", "--quiet", "origin/nowhere"], &[]).map(|_| ());

    let dest = dir.path().join("root/run-2/repo");
    assert!(store.clone_through(&url, &dest, &[], &missing).is_err());
    assert!(!dest.exists(), "nothing left of the failed clone");
    assert!(repo.exists(), "the Dépôt de référence is kept");
    assert_eq!(
        store
            .clone_through(&url, &dest, &[], &checkout_main)
            .unwrap(),
        Served::Fetched,
        "and served again, not downloaded whole"
    );
}

#[test]
fn a_refusal_never_says_the_credentials_of_the_url() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(&dir.path().join("root"));
    let err = store
        .clone_through(
            "https://user:s3cret@127.0.0.1:9/team/app.git",
            &dir.path().join("root/run-1/repo"),
            &[],
            &checkout_main,
        )
        .unwrap_err();
    let said = format!("{err:#}");
    assert!(!said.contains("s3cret"), "{said}");
    assert!(said.contains("https://127.0.0.1:9/team/app.git"), "{said}");
}

#[test]
fn the_runner_says_its_setting_in_its_units() {
    assert_eq!(
        describe(ReferenceRepos::DEFAULT),
        "reference repositories within 10240 MiB, removed after 7d unused"
    );
    assert_eq!(
        describe(ReferenceRepos::bounded(1 << 20, Duration::from_secs(1800))),
        "reference repositories within 1 MiB, removed after 30m unused"
    );
    assert!(describe(ReferenceRepos::off()).contains("--reference off"));
}
