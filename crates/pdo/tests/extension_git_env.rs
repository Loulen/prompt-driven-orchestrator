//! **The environment of a network git operation of the daemon**, on a real
//! daemon with the test extension and a remote that asks for credentials: an
//! Actor's clone, fetch, Source de skills, archive and Trigger fetch run with what the
//! extension provides for them (a credential helper through `GIT_CONFIG_*`),
//! the secret never sits in an argv, and a refusal names whose credentials were
//! refused.

use std::path::Path;
use std::time::Duration;

use pdo::extension_api::{Actor, GitOperationKind};
use serde_json::{json, Value};

use crate::common::flow::{git, seed_solo, worktree};
use crate::common::TestDaemon;
use crate::extension_merge_state::{finish, launch};
use crate::test_extension::{Control, Refusal, TestExtension, ACTOR_HEADER};

#[path = "../../pdo-workspace/tests/adapters/git_http.rs"]
mod git_http;

use git_http::{helper_log, provided_env, write_helper, AuthGitServer};

fn seed(repo: &Path) -> anyhow::Result<()> {
    seed_solo(repo, &[("solo", false)])
}

fn alice() -> Actor {
    Actor::Identified {
        namespace: "test".into(),
        id: "alice".into(),
    }
}

/// `method path` as the test Actor `who`: the status and the JSON answer.
async fn call(
    daemon: &TestDaemon,
    who: &str,
    method: reqwest::Method,
    path: &str,
    body: Option<Value>,
) -> (u16, Value) {
    let mut request = reqwest::Client::new()
        .request(method, format!("{}{path}", daemon.url()))
        .header(ACTOR_HEADER, who);
    if let Some(body) = body {
        request = request.json(&body);
    }
    let resp = request.send().await.unwrap();
    let status = resp.status().as_u16();
    (status, resp.json().await.unwrap_or(Value::Null))
}

/// Clone `url` into `path` as `who`, and wait for the clone to end.
async fn clone_as(daemon: &TestDaemon, who: &str, url: &str, path: &Path) -> Value {
    let (status, job) = call(
        daemon,
        who,
        reqwest::Method::POST,
        "/repos/clones",
        Some(json!({ "url": url, "path": path })),
    )
    .await;
    assert!(status == 200 || status == 202, "{status} {job}");
    let id = job["id"].as_str().unwrap().to_string();
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    loop {
        let (_, job) = call(
            daemon,
            who,
            reqwest::Method::GET,
            &format!("/repos/clones/{id}"),
            None,
        )
        .await;
        if job["state"] != "running" {
            return job;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the clone never ended"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// A daemon with the test extension providing `alice`'s credentials for the
/// served remote, and the helper's log.
async fn daemon_for(
    server: &AuthGitServer,
    scratch: &Path,
) -> (TestDaemon, Control, std::path::PathBuf) {
    let (ext, control) = TestExtension::new(Refusal::Nothing);
    let daemon = TestDaemon::spawn_with_extensions(seed, ext.boxed())
        .await
        .unwrap();
    let (helper, log) = write_helper(scratch);
    control.launch.set_git_env(
        "alice",
        provided_env(&helper, &log, &server.secret),
        Some("the test token".into()),
    );
    (daemon, control, log)
}

#[tokio::test]
async fn a_clone_and_a_fetch_take_the_credentials_provided_for_their_actor() {
    let server = AuthGitServer::start().await;
    let scratch = tempfile::tempdir().unwrap();
    let (daemon, control, log) = daemon_for(&server, scratch.path()).await;
    let host = server.url.split('/').nth(2).unwrap().to_string();

    // Alice adds the repository by its URL: cloned with her helper.
    let mine = scratch.path().join("clones/app");
    let done = clone_as(&daemon, "alice", &server.url, &mine).await;
    assert_eq!(done["state"], "done", "{done}");
    assert!(mine.join("README.md").is_file());
    let said = helper_log(&log);
    assert!(said.contains("called"), "{said}");
    assert!(!said.contains("leaked"), "{said}");
    let asked = control.launch.git_asks();
    assert_eq!(
        (&asked[0].actor, asked[0].kind, asked[0].url.as_str()),
        (&alice(), GitOperationKind::Clone, server.url.as_str())
    );

    // Bob has nothing provided: the daemon's credentials, refused by name,
    // for a new clone and for the reuse of Alice's.
    let theirs = scratch.path().join("clones/other");
    let refused = clone_as(&daemon, "bob", &server.url, &theirs).await;
    assert_eq!(refused["state"], "failed", "{refused}");
    let error = refused["error"].as_str().unwrap();
    assert!(
        error.starts_with(&format!(
            "The daemon's git credentials were refused for {host}"
        )),
        "{error}"
    );
    let reused = clone_as(&daemon, "bob", &server.url, &mine).await;
    assert_eq!(reused["state"], "failed", "{reused}");
    assert!(
        reused["error"]
            .as_str()
            .unwrap()
            .starts_with("The daemon's git credentials were refused"),
        "{reused}"
    );

    // New Run's fetch: Alice's passes, Bob's names the daemon's credentials.
    let path = urlencode(&mine.display().to_string());
    let (status, list) = call(
        &daemon,
        "alice",
        reqwest::Method::POST,
        &format!("/repos/fetch?path={path}"),
        None,
    )
    .await;
    assert_eq!(status, 200, "{list}");
    assert!(list["fetch_error"].is_null(), "{list}");
    let (_, list) = call(
        &daemon,
        "bob",
        reqwest::Method::POST,
        &format!("/repos/fetch?path={path}"),
        None,
    )
    .await;
    assert_eq!(list["fetch_error"]["kind"], "auth", "{list}");
    assert!(
        list["fetch_error"]["message"]
            .as_str()
            .unwrap()
            .starts_with("The daemon's git credentials were refused"),
        "{list}"
    );

    // A refusal of what was provided names the Actor and the label.
    control.launch.set_git_env(
        "alice",
        provided_env(Path::new("/bin/true"), &log, "wrong"),
        Some("the test token".into()),
    );
    let (_, list) = call(
        &daemon,
        "alice",
        reqwest::Method::POST,
        &format!("/repos/fetch?path={path}"),
        None,
    )
    .await;
    let message = list["fetch_error"]["message"].as_str().unwrap_or_default();
    assert!(
        message.starts_with(&format!(
            "The credentials provided for Alice (the test token) were refused for {host}"
        )),
        "{list}"
    );
    assert!(!helper_log(&log).contains("leaked"));
}

#[tokio::test]
async fn a_source_of_skills_is_scanned_with_the_credentials_of_its_actor() {
    let server = AuthGitServer::start().await;
    let scratch = tempfile::tempdir().unwrap();
    let (daemon, control, log) = daemon_for(&server, scratch.path()).await;

    let (status, scan) = call(
        &daemon,
        "alice",
        reqwest::Method::POST,
        "/settings/skills/scan",
        Some(json!({ "scan_id": "scan-alice", "source": server.url })),
    )
    .await;
    assert_eq!(status, 200, "{scan}");
    assert!(helper_log(&log).contains("called"));
    assert!(!helper_log(&log).contains("leaked"));
    assert!(control
        .launch
        .git_asks()
        .iter()
        .any(|op| op.kind == GitOperationKind::Skills && op.actor == alice()));

    let (status, refused) = call(
        &daemon,
        "bob",
        reqwest::Method::POST,
        "/settings/skills/scan",
        Some(json!({ "scan_id": "scan-bob", "source": server.url })),
    )
    .await;
    assert_eq!(status, 502, "{refused}");
    assert!(
        refused
            .to_string()
            .contains("The daemon's git credentials were refused"),
        "{refused}"
    );
}

#[tokio::test]
async fn the_fetch_before_a_fire_takes_the_credentials_of_the_triggers_last_editor() {
    let server = AuthGitServer::start().await;
    let scratch = tempfile::tempdir().unwrap();
    let (daemon, control, log) = daemon_for(&server, scratch.path()).await;
    let repo = daemon.target_repo();
    let out = std::process::Command::new("git")
        .args(["remote", "add", "origin", &server.url])
        .current_dir(&repo)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let (status, trigger) = call(
        &daemon,
        "alice",
        reqwest::Method::POST,
        "/triggers",
        Some(json!({
            "name": "nightly",
            "pipeline_id": "solo",
            "cron": "0 3 * * *",
            "input_template": "go",
            "target_repo": repo,
        })),
    )
    .await;
    assert_eq!(status, 201, "{trigger}");
    let id = trigger["id"].as_str().unwrap().to_string();

    daemon.force_trigger_due(&id).await;
    daemon.run_trigger_tick().await;

    let fetch = control
        .launch
        .git_asks()
        .into_iter()
        .find(|op| op.kind == GitOperationKind::TriggerFetch)
        .expect("the fire fetched through the hook");
    assert_eq!(fetch.actor, alice(), "its last editor, not the Trigger");
    assert!(helper_log(&log).contains("called"));
    assert!(!helper_log(&log).contains("leaked"));
    let fires = daemon.get_json(&format!("/triggers/{id}/fires")).await;
    assert_eq!(fires[0]["outcome"], "fired", "{fires}");
    let run_id = fires[0]["run_id"].as_str().expect("the fire started a Run");
    let detail = daemon.get_json(&format!("/runs/{run_id}")).await;
    assert!(
        detail["source_fetch_error"].is_null(),
        "the fetch passed: {detail}"
    );
}

/// A clone of `origin` with `second` beside it, both fetched once. Awaited, for
/// the servers answer from the thread of the test.
async fn clone_with_two_remotes(
    origin: &AuthGitServer,
    second: &AuthGitServer,
    helper: &Path,
    log: &Path,
    dest: &Path,
) {
    let git = async |dir: &Path, secret: &str, args: &[&str]| {
        let out = tokio::process::Command::new("git")
            .args(args)
            .envs(provided_env(helper, log, secret))
            .env("GIT_TERMINAL_PROMPT", "0")
            .current_dir(dir)
            .kill_on_drop(true)
            .output();
        let out = tokio::time::timeout(Duration::from_secs(60), out)
            .await
            .unwrap_or_else(|_| panic!("git {args:?} never ended"))
            .unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "git {args:?}: {said}");
    };
    let parent = dest.parent().unwrap();
    let to = dest.to_str().unwrap();
    git(parent, &origin.secret, &["clone", "-q", &origin.url, to]).await;
    std::fs::write(dest.join(".git/info/exclude"), ".pdo/\n").unwrap();
    git(dest, "", &["remote", "add", "second", &second.url]).await;
    git(dest, &second.secret, &["fetch", "-q", "second"]).await;
}

#[tokio::test]
async fn each_remote_of_a_repository_is_read_with_its_own_identity() {
    let (origin, second) = (AuthGitServer::start().await, AuthGitServer::start().await);
    let scratch = tempfile::tempdir().unwrap();
    let (ext, control) = TestExtension::new(Refusal::Nothing);
    let daemon = TestDaemon::spawn_with_extensions(seed, ext.boxed())
        .await
        .unwrap();
    let (helper, log) = write_helper(scratch.path());
    let repo = scratch.path().join("app");
    clone_with_two_remotes(&origin, &second, &helper, &log, &repo).await;
    for server in [&origin, &second] {
        control.launch.set_git_env(
            &format!("alice {}", server.url),
            provided_env(&helper, &log, &server.secret),
            None,
        );
    }
    let host = second.url.split('/').nth(2).unwrap().to_string();
    let launch = |branch: &'static str| {
        let (daemon, repo) = (&daemon, &repo);
        async move {
            let body = json!({
                "pipeline": "solo", "input": "go", "target_repo": repo, "source_branch": branch,
            });
            call(daemon, "alice", reqwest::Method::POST, "/runs", Some(body)).await
        }
    };

    // Each is read with its own: a Run starts from a branch of the second.
    let (status, run) = launch("second/main").await;
    assert_eq!(status, 201, "{run}");
    let asked: Vec<_> = control.launch.git_asks();
    let urls: Vec<_> = asked.iter().map(|op| op.url.as_str()).collect();
    assert_eq!(urls, [origin.url.as_str(), second.url.as_str()]);
    let detail = daemon
        .get_json(&format!("/runs/{}", run["run_id"].as_str().unwrap()))
        .await;
    assert!(detail["unread_remotes"].is_null(), "{detail}");

    // The second's identity withdrawn: a Run from origin starts and says it.
    let second_env = format!("alice {}", second.url);
    control
        .launch
        .set_git_env(&second_env, Default::default(), None);
    for body in [json!({ "source_branch": "origin/main" }), json!({})] {
        let mut body = body;
        body["pipeline"] = json!("solo");
        body["input"] = json!("go");
        body["target_repo"] = json!(repo);
        let (status, run) =
            call(&daemon, "alice", reqwest::Method::POST, "/runs", Some(body)).await;
        assert_eq!(status, 201, "{run}");
        let detail = daemon
            .get_json(&format!("/runs/{}", run["run_id"].as_str().unwrap()))
            .await;
        assert_eq!(detail["source_branch"], "origin/main", "{detail}");
        assert_eq!(detail["unread_remotes"][0]["remote"], "second", "{detail}");
        assert_eq!(detail["unread_remotes"][0]["host"], host.as_str());
        assert!(detail["source_fetch_error"].is_null(), "{detail}");
    }

    // From a branch of the second: refused, naming its address and its host.
    let (status, refused) = launch("second/main").await;
    assert_eq!(status, 409, "{refused}");
    assert_eq!(refused["code"], "run_refused");
    assert_eq!(refused["refusal"]["code"], "git_credentials_refused");
    let error = refused["error"].as_str().unwrap();
    assert!(
        error.starts_with(&format!(
            "The Run is refused: the daemon's git credentials were refused for {host} \
             while reading the remote `second` ({})",
            second.url
        )),
        "{error}"
    );
    assert!(!helper_log(&log).contains("leaked"));
}

#[tokio::test]
async fn the_fetch_before_a_refused_archive_takes_the_credentials_of_who_archives() {
    let server = AuthGitServer::start().await;
    let scratch = tempfile::tempdir().unwrap();
    let (daemon, control, log) = daemon_for(&server, scratch.path()).await;
    git(
        daemon.repo_root(),
        &["remote", "add", "origin", &server.url],
    );
    let run_id = launch(&daemon, json!({})).await;
    std::fs::write(worktree(&daemon, &run_id).join("a.txt"), "work\n").unwrap();
    finish(&daemon, &run_id).await;
    let before = control.launch.git_asks().len();

    let mut details = Vec::new();
    for who in ["alice", "bob"] {
        let (status, refusal) = call(
            &daemon,
            who,
            reqwest::Method::POST,
            &format!("/runs/{run_id}/commands"),
            Some(json!({ "kind": "cleanup_run" })),
        )
        .await;
        assert_eq!(status, 409, "{refusal}");
        details.push(refusal["runs"][0]["repos"][0]["detail"].clone());
    }
    let asks = control.launch.git_asks().split_off(before);
    assert_eq!(asks.len(), 2, "one fetch by archive");
    assert_eq!(
        (&asks[0].actor, asks[0].kind),
        (&alice(), GitOperationKind::Fetch)
    );
    assert_ne!(asks[1].actor, alice());
    assert!(helper_log(&log).contains("called"));
    assert!(!helper_log(&log).contains("leaked"));
    assert_eq!(details[0], Value::Null, "Alice's fetch passed");
    assert!(
        details[1].as_str().unwrap().starts_with(
            "Could not refresh from the remote (The daemon's git credentials were refused"
        ),
        "{details:?}"
    );
}

fn urlencode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}
