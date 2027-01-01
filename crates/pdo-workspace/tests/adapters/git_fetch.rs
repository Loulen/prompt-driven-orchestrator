//! The fetch verb and the date it leaves, against a real origin (#802).

use pdo_workspace::adapters::git::branches::list_branches;
use pdo_workspace::adapters::git::fetch::{fetch_in_flight, fetch_remotes};
use pdo_workspace::adapters::git::fetch_head::last_fetch_at;
use pdo_workspace::adapters::git::repository::{ref_exists, remotes};
use pdo_workspace::application::FETCH_TIMEOUT;
use pdo_workspace::domain::branches::FetchErrorKind;

use std::time::{Duration, Instant};

use crate::common::*;

#[test]
fn last_fetch_at_is_absent_before_any_fetch_and_set_after_one() {
    let tmp = tempfile::tempdir().unwrap();
    init_test_repo(tmp.path());
    assert_eq!(
        last_fetch_at(tmp.path()),
        None,
        "a repo that never fetched has no date to show"
    );

    let (_origin, work) = init_repo_with_remote();
    run_git(work.path(), &["fetch", "--quiet", "origin"]);
    let date = last_fetch_at(work.path()).expect("FETCH_HEAD dates the fetch");
    assert!(
        chrono::DateTime::parse_from_rfc3339(&date).is_ok(),
        "{date}"
    );
}

#[test]
fn last_fetch_at_reads_an_empty_fetch_head_as_never() {
    // What a fetch that reached no remote leaves behind — freshly dated, but
    // zero bytes. Reporting its mtime would print "fetched just now" over
    // numbers nobody refreshed. Reproduced here as a plain truncation, which is
    // exactly what a terminal `git fetch` does when it fails.
    let (_origin, work) = init_repo_with_remote();
    run_git(work.path(), &["fetch", "--quiet", "origin"]);
    std::fs::write(work.path().join(".git/FETCH_HEAD"), b"").unwrap();
    assert_eq!(last_fetch_at(work.path()), None);
}

#[tokio::test]
async fn fetch_all_remotes_makes_a_new_origin_commit_visible() {
    let (origin, work) = init_repo_with_remote();
    // Origin moves ahead and the clone has NOT fetched: the gap is invisible.
    commit_n(origin.path(), 3, "after-clone");
    let before = branch_named(&list_branches(work.path()).unwrap(), "main").clone();
    assert_eq!(before.behind, Some(0), "stale refs still look level");

    assert_eq!(
        fetch_all_remotes(work.path(), &Default::default()).await,
        None,
        "fetch succeeded"
    );

    let after = branch_named(&list_branches(work.path()).unwrap(), "main").clone();
    assert_eq!(
        after.behind,
        Some(3),
        "the fetch made the three commits visible"
    );
    assert!(last_fetch_at(work.path()).is_some());
}

#[tokio::test]
async fn fetch_all_remotes_prunes_a_branch_that_vanished_upstream() {
    let (origin, work) = init_repo_with_remote();
    run_git(origin.path(), &["branch", "-D", "feature-remote-only"]);

    assert_eq!(
        fetch_all_remotes(work.path(), &Default::default()).await,
        None
    );

    let branches = list_branches(work.path()).unwrap();
    assert!(
        !branches
            .iter()
            .any(|b| b.name == "origin/feature-remote-only"),
        "a ref deleted upstream must be pruned away: {branches:?}"
    );
}

#[test]
fn the_remotes_are_listed_origin_first_and_say_which_a_fetch_leaves_out() {
    let tmp = tempfile::tempdir().unwrap();
    init_test_repo(tmp.path());
    assert_eq!(remotes(tmp.path()), Ok(vec![]), "a local repo has none");

    run_git(tmp.path(), &["remote", "add", "a.dotted", "/srv/a.git"]);
    run_git(tmp.path(), &["remote", "add", "origin", "/srv/o.git"]);
    run_git(tmp.path(), &["config", "remote.a.dotted.skipFetchAll", "1"]);
    let listed = remotes(tmp.path()).unwrap();
    let said: Vec<_> = listed
        .iter()
        .map(|r| (r.name.as_str(), r.url(), r.skipped))
        .collect();
    assert_eq!(
        said,
        [
            ("origin", Some("/srv/o.git"), false),
            ("a.dotted", Some("/srv/a.git"), true)
        ]
    );
}

/// `work` with `origin` and `upstream`, both ahead of what it last fetched
/// and both with the new tag `v1`, and a branch gone from `upstream`.
fn two_moved_remotes() -> (tempfile::TempDir, tempfile::TempDir, tempfile::TempDir) {
    let (origin, work) = init_repo_with_remote();
    let upstream = add_upstream_with_same_branch(work.path());
    for remote in [&origin, &upstream] {
        commit_n(remote.path(), 1, "moved");
        run_git(remote.path(), &["tag", "v1"]);
    }
    run_git(upstream.path(), &["branch", "-D", "feature-remote-only"]);
    (origin, upstream, work)
}

#[tokio::test]
async fn several_remotes_are_all_read_and_each_pruned_of_its_own_branches() {
    let (_origin, _upstream, work) = two_moved_remotes();
    assert_eq!(
        fetch_all_remotes(work.path(), &Default::default()).await,
        None,
        "the tag they share stops neither"
    );
    let has = |branch: &str| ref_exists(work.path(), &format!("refs/remotes/{branch}"));
    assert!(!has("upstream/feature-remote-only"), "pruned");
    assert!(
        has("origin/feature-remote-only"),
        "another remote's branch stays"
    );
    let fetched = std::fs::read_to_string(work.path().join(".git/FETCH_HEAD")).unwrap();
    assert_eq!(
        fetched.matches("branch 'main' of").count(),
        2,
        "one line per remote, none left from before: {fetched}"
    );
}

#[tokio::test]
async fn a_remote_that_fails_keeps_no_other_from_being_read() {
    let (_origin, _upstream, work) = two_moved_remotes();
    let env = Default::default();
    let both = [remote_fetch("origin", &env), remote_fetch("upstream", &env)];
    run_git(
        work.path(),
        &["remote", "set-url", "upstream", "/nonexistent/repo.git"],
    );
    let outcomes = fetch_remotes(work.path(), &both, FETCH_TIMEOUT).await;
    assert!(
        outcomes[0].is_none() && outcomes[1].is_some(),
        "{outcomes:?}"
    );
    let main = branch_named(&list_branches(work.path()).unwrap(), "main").clone();
    assert_eq!(main.behind, Some(1), "origin's new commit is there");
}

#[tokio::test]
async fn the_date_stands_when_origin_fails_beside_a_remote_that_answers() {
    let (_origin, _upstream, work) = two_moved_remotes();
    run_git(work.path(), &["fetch", "--quiet", "origin"]);
    let dated_at = last_fetch_at(work.path()).expect("a first successful fetch");
    run_git(
        work.path(),
        &["remote", "set-url", "origin", "/nonexistent/repo.git"],
    );
    assert!(fetch_all_remotes(work.path(), &Default::default())
        .await
        .is_some());
    assert_eq!(last_fetch_at(work.path()), Some(dated_at));
}

#[tokio::test]
async fn silent_hosts_cost_the_timeout_once_and_leave_the_others_read() {
    // A host that accepts and never answers: the reads share one deadline.
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = silent.local_addr().unwrap().port();
    let (_origin, _upstream, work) = two_moved_remotes();
    for name in ["mute-a", "mute-b"] {
        let url = format!("http://127.0.0.1:{port}/{name}.git");
        run_git(work.path(), &["remote", "add", name, &url]);
    }
    let env = crate::git_http::bare_env();
    let all = ["origin", "mute-a", "mute-b", "upstream"].map(|name| remote_fetch(name, &env));
    let started = std::time::Instant::now();
    let within = std::time::Duration::from_secs(5);
    let outcomes = fetch_remotes(work.path(), &all, within).await;
    let elapsed = started.elapsed();
    assert!(elapsed < within * 2, "one timeout for both: {elapsed:?}");
    assert!(
        outcomes[0].is_none() && outcomes[3].is_none(),
        "{outcomes:?}"
    );
    for mute in &outcomes[1..3] {
        assert_eq!(
            mute.as_ref().map(|e| e.kind),
            Some(FetchErrorKind::Timeout),
            "{outcomes:?}"
        );
    }
}

#[tokio::test]
async fn a_failed_fetch_leaves_the_list_and_the_previous_date_intact() {
    let (_origin, work) = init_repo_with_remote();
    run_git(work.path(), &["fetch", "--quiet", "origin"]);
    let dated_at = last_fetch_at(work.path()).expect("a first successful fetch");

    // Break the remote the way an offline machine or a moved repo would.
    run_git(
        work.path(),
        &["remote", "set-url", "origin", "/nonexistent/repo.git"],
    );
    let error = fetch_all_remotes(work.path(), &Default::default())
        .await
        .expect("a failure");
    assert!(
        !error.message.is_empty(),
        "git's own words reach the popover"
    );

    // ADR-0070 §1: the écart degrades to "unknown, as of the last successful
    // fetch" — the list itself is untouched and launching stays possible.
    let branches = list_branches(work.path()).unwrap();
    assert!(branches.iter().any(|b| b.name == "main"));
    // git truncates and re-dates FETCH_HEAD on its way into a doomed fetch, so
    // without the restore this reads as "fetched just now" over refs nobody
    // refreshed — and the popover's "last successful fetch 2 d ago" would be a
    // fabrication. The date must be the one the LAST SUCCESS left.
    assert_eq!(
        last_fetch_at(work.path()).as_deref(),
        Some(dated_at.as_str()),
        "a failed fetch must leave the last successful fetch's date standing"
    );
}

#[tokio::test]
async fn concurrent_fetches_of_one_repo_share_a_single_flight() {
    let (_origin, work) = init_repo_with_remote();
    let path = work.path().to_path_buf();
    let outcomes = futures_util::future::join_all((0..4).map(|_| {
        let path = path.clone();
        async move { fetch_all_remotes(&path, &Default::default()).await }
    }))
    .await;
    assert!(
        outcomes.iter().all(|o| o.is_none()),
        "every joined caller reads the leader's outcome: {outcomes:?}"
    );
    assert!(
        !fetch_in_flight()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .keys()
            .any(|(repo, _)| repo == &path),
        "the flight is released, so the next ask fetches for real"
    );
}

/// No flight of `path` is left in the in-flight map.
fn no_flight_of(path: &std::path::Path) -> bool {
    !fetch_in_flight()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .keys()
        .any(|(repo, _)| repo == path)
}

#[tokio::test]
async fn a_leader_dropped_mid_fetch_releases_its_flight() {
    // An HTTP client that goes away mid-fetch drops the handler's future. The
    // flight it led must not outlive it: every later fetch of the repo would
    // join a dead sender and answer "ended without a result" until a restart.
    use futures_util::FutureExt;
    let (_origin, work) = init_repo_with_remote();
    let path = work.path().to_path_buf();
    let env = std::collections::BTreeMap::new();
    let mut leader = Box::pin(fetch_all_remotes(&path, &env));
    assert!(
        (&mut leader).now_or_never().is_none(),
        "the leader is waiting on git"
    );
    drop(leader);
    assert!(
        no_flight_of(&path),
        "the dropped leader released its flight"
    );
    assert_eq!(
        fetch_all_remotes(&path, &Default::default()).await,
        None,
        "the next ask fetches for real"
    );
}

#[tokio::test]
async fn a_follower_takes_over_when_its_leader_is_dropped() {
    use futures_util::FutureExt;
    let (_origin, work) = init_repo_with_remote();
    let path = work.path().to_path_buf();
    let env = std::collections::BTreeMap::new();
    let mut leader = Box::pin(fetch_all_remotes(&path, &env));
    assert!((&mut leader).now_or_never().is_none());
    let mut follower = Box::pin(fetch_all_remotes(&path, &env));
    assert!(
        (&mut follower).now_or_never().is_none(),
        "the follower joined the leader's flight"
    );
    drop(leader);
    assert_eq!(
        follower.await,
        None,
        "a follower whose leader vanished fetches itself instead of failing"
    );
    assert!(no_flight_of(&path));
}

/// Point `origin` of `repo` at a server that takes the connection and never
/// answers; it stops with the listener.
fn silence_origin(repo: &std::path::Path) -> std::net::TcpListener {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("git://{}/repo.git", listener.local_addr().unwrap());
    run_git(repo, &["remote", "set-url", "origin", &url]);
    listener
}

#[tokio::test]
async fn a_remote_that_never_answers_ends_the_fetch_at_its_bound() {
    let (_origin, work) = init_repo_with_remote();
    run_git(work.path(), &["fetch", "--quiet", "origin"]);
    let dated_at = last_fetch_at(work.path()).expect("a first successful fetch");
    let _silent = silence_origin(work.path());

    let asked = Instant::now();
    let error =
        fetch_all_remotes_within(work.path(), &Default::default(), Duration::from_secs(1)).await;
    let took = asked.elapsed();
    let error = error.expect("no answer");
    assert_eq!(error.kind, FetchErrorKind::Timeout);
    assert_eq!(error.message, "git fetch did not finish within 1s");
    assert!(
        took >= Duration::from_secs(1) && took < Duration::from_secs(10),
        "{took:?}"
    );
    assert_eq!(
        last_fetch_at(work.path()).as_deref(),
        Some(dated_at.as_str()),
        "the last successful fetch keeps its date"
    );
}

#[tokio::test]
async fn a_caller_that_leaves_mid_fetch_keeps_the_previous_date() {
    // Ctrl-C on `pdo run archive`, a page reloaded while the dialog checks: the
    // request's future is dropped while git holds a truncated FETCH_HEAD.
    let (_origin, work) = init_repo_with_remote();
    run_git(work.path(), &["fetch", "--quiet", "origin"]);
    let dated_at = last_fetch_at(work.path()).expect("a first successful fetch");
    let _silent = silence_origin(work.path());

    let env = std::collections::BTreeMap::new();
    let fetch_head = work.path().join(".git/FETCH_HEAD");
    let git_truncated_fetch_head = async {
        while std::fs::metadata(&fetch_head).unwrap().len() > 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::select! {
        error = fetch_all_remotes_within(work.path(), &env, Duration::from_secs(2)) => {
            panic!("the caller leaves before the end: {error:?}")
        }
        () = git_truncated_fetch_head => {}
    }
    assert_eq!(
        last_fetch_at(work.path()).as_deref(),
        Some(dated_at.as_str()),
        "while the abandoned fetch still runs too"
    );

    // The next refusal quotes this date: it must be the last success's.
    let error = fetch_all_remotes_within(work.path(), &env, Duration::from_secs(4)).await;
    assert_eq!(error.expect("no answer").kind, FetchErrorKind::Timeout);
    assert_eq!(
        last_fetch_at(work.path()).as_deref(),
        Some(dated_at.as_str()),
        "an abandoned fetch keeps the last successful fetch's date"
    );
}

#[tokio::test]
async fn a_shorter_bound_never_waits_for_a_longer_fetch_of_the_same_repo() {
    let (_origin, work) = init_repo_with_remote();
    let _silent = silence_origin(work.path());
    let env = std::collections::BTreeMap::new();
    let asked = Instant::now();
    let fetch = |secs| {
        let (path, env) = (work.path(), &env);
        async move {
            let error = fetch_all_remotes_within(path, env, Duration::from_secs(secs)).await;
            (error.expect("no answer"), asked.elapsed())
        }
    };
    // The long one asks first: it holds the repository while the short waits.
    let ((long, long_took), (short, short_took)) = tokio::join!(fetch(4), fetch(1));
    assert_eq!(short.message, "git fetch did not finish within 1s");
    assert_eq!(long.message, "git fetch did not finish within 4s");
    assert_eq!(short.kind, FetchErrorKind::Timeout);
    assert!(short_took < Duration::from_secs(4), "{short_took:?}");
    assert!(long_took >= Duration::from_secs(4), "{long_took:?}");
    assert!(no_flight_of(work.path()));
}

#[tokio::test]
async fn a_repository_and_its_worktree_never_fetch_at_once() {
    // They share one FETCH_HEAD: the second would take the first's truncated
    // file for the last successful fetch, and put that back.
    let (_origin, work) = init_repo_with_remote();
    run_git(work.path(), &["fetch", "--quiet", "origin"]);
    let dated_at = last_fetch_at(work.path()).expect("a first successful fetch");
    let dir = tempfile::tempdir().unwrap();
    let linked = dir.path().join("linked");
    let linked_arg = linked.to_string_lossy().to_string();
    run_git(work.path(), &["worktree", "add", "--detach", &linked_arg]);
    let _silent = silence_origin(work.path());

    let env = std::collections::BTreeMap::new();
    let (first, second) = tokio::join!(
        fetch_all_remotes_within(work.path(), &env, Duration::from_secs(1)),
        fetch_all_remotes_within(&linked, &env, Duration::from_secs(2)),
    );
    assert_eq!(first.expect("no answer").kind, FetchErrorKind::Timeout);
    assert_eq!(second.expect("no answer").kind, FetchErrorKind::Timeout);
    for path in [work.path(), &linked] {
        assert_eq!(
            last_fetch_at(path).as_deref(),
            Some(dated_at.as_str()),
            "{path:?}"
        );
    }
}
