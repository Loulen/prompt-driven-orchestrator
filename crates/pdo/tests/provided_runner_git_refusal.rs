//! A clone a remote refuses the credentials of, at the preparation of a Run
//! on a Runner an extension provides (CORE-444, CORE-441): the Run, created
//! at once, fails with the refusal's sentence, naming the host, whose
//! credentials and the remedy; no node starts and the provider frees its
//! place.
//!
//! The secondary repository's `origin` is `https://git.example.test/…`; the
//! Runner's git sends that host to a remote helper that refuses as a host
//! asking for a username does.
//!
//! - the daemon's credentials refused: the extension's hint is the remedy,
//!   `pdo run create --wait-prepared` exits `5` with the same sentence;
//! - the credentials an extension provides refused, without a hint: they are
//!   named with their label, the core's remedy follows.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use serde_json::{json, Value};

use crate::common::flow::git;
use crate::provided_runner::{events, fixture, script, wait_for, Fixture, PIPELINE};

/// The host of the secondary's `origin`.
const HOST: &str = "git.example.test";

/// What the remote helper says: a host asking for a username nobody gives.
const REFUSING_HELPER: &str = "#!/usr/bin/env bash\n\
     echo \"fatal: could not read Username for 'https://git.example.test': \
     terminal prompts disabled\" >&2\n\
     exit 128\n";

/// The provided Runner, its git sending `https://git.example.test/` to the
/// refusing helper.
async fn refusing_fixture() -> Fixture {
    fixture([script("a"), script("b")], |setup| {
        let bin = setup.home.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let helper = bin.join("git-remote-refuse");
        std::fs::write(&helper, REFUSING_HELPER).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        std::fs::write(
            setup.home.join(".gitconfig"),
            format!(
                "[user]\n\temail = runner@example.com\n\tname = Runner\n\
                 [url \"refuse::https://{HOST}/\"]\n\tinsteadOf = https://{HOST}/\n"
            ),
        )
        .unwrap();
        let path = std::env::var("PATH").unwrap_or_default();
        setup
            .env
            .push(("PATH".into(), format!("{}:{path}", bin.display())));
    })
    .await
}

/// A secondary repository whose commit is on its `origin`, at `HOST`.
fn secondary(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.email", "test@example.com"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "commit.gpgsign", "false"]);
    std::fs::write(dir.join("lib.txt"), "lib\n").unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-q", "-m", "lib"]);
    git(
        dir,
        &[
            "remote",
            "add",
            "origin",
            &format!("https://{HOST}/acme/lib.git"),
        ],
    );
    git(dir, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
}

fn target_repos(f: &Fixture, lib: &Path) -> Value {
    json!([{ "repo": f.daemon.target_repo() }, { "repo": lib }])
}

/// `POST /runs` with the secondary: its status and body.
async fn post_run(f: &Fixture, lib: &Path) -> (u16, Value) {
    let resp = reqwest::Client::new()
        .post(format!("{}/runs", f.daemon.url()))
        .json(&json!({
            "pipeline": PIPELINE,
            "input": "hello",
            "target_repo": f.daemon.target_repo(),
            "target_repos": target_repos(f, lib),
        }))
        .send()
        .await
        .unwrap();
    (resp.status().as_u16(), resp.json().await.unwrap())
}

/// The Run `run_id`, once its preparation ended: failed with `sentence`,
/// no node started; returned.
async fn failed_with(f: &Fixture, run_id: &str, sentence: &str) -> Value {
    let run = wait_for(
        &f.daemon,
        run_id,
        "the preparation to end",
        Duration::from_secs(60),
        |r| r["status"] != "preparing",
    )
    .await;
    assert_eq!(run["status"], "failed", "{run:#}");
    assert_eq!(run["failure_reason"], sentence, "{run:#}");
    let started = events(&f.daemon, run_id)
        .await
        .iter()
        .any(|e| e["kind"] == "node_started");
    assert!(!started, "no node started: {run:#}");
    run
}

#[tokio::test]
async fn a_secondary_whose_clone_refuses_the_daemons_credentials_fails_the_run_by_name() {
    let f = refusing_fixture().await;
    let libs = tempfile::tempdir().unwrap();
    let lib = libs.path().join("lib");
    secondary(&lib);
    f.control.launch.set_git_hint(
        "local_operator",
        Some("Store a token in your profile.".into()),
    );

    let (status, body) = post_run(&f, &lib).await;
    assert_eq!(status, 201, "answered at its Affectation: {body:#}");
    let run_id = body["run_id"].as_str().unwrap().to_string();
    let expected = format!(
        "The Run is refused: the daemon's git credentials were refused for {HOST} while \
         cloning the secondary repository https://{HOST}/acme/lib.git. Store a token in your \
         profile."
    );
    let run = failed_with(&f, &run_id, &expected).await;
    // CORE-442: the detail keeps where the preparation failed, its cause and
    // its remedy apart, for the banner of the failure.
    let failure = &run["preparation_failure"];
    assert_eq!(failure["phase"], "cloning", "{run:#}");
    assert_eq!(failure["code"], "git_credentials_refused", "{run:#}");
    assert_eq!(
        failure["remedy"], "Store a token in your profile.",
        "{run:#}"
    );
    assert!(
        failure["cause"]
            .as_str()
            .is_some_and(|c| c.contains(HOST) && !c.contains("Store a token")),
        "{run:#}"
    );
    assert_eq!(
        f.control.runners.forgotten(),
        vec![run_id.clone()],
        "the provider frees the Run's place"
    );

    // The CLI, waiting for the preparation, exits 5 with the same sentence.
    let (url, primary, lib_arg) = (
        f.daemon.url().to_string(),
        f.daemon.target_repo().to_string(),
        target_repos(&f, &lib).to_string(),
    );
    let output = tokio::task::spawn_blocking(move || {
        Command::new(env!("CARGO_BIN_EXE_pdo"))
            .args([
                "run",
                "create",
                PIPELINE,
                "--input",
                "hello",
                "--wait-prepared",
            ])
            .args(["--target-repo", &primary, "--target-repos", &lib_arg])
            .env("PDO_DAEMON_URL", url)
            .env_remove("PDO_RUN_ID")
            .env_remove("PDO_NODE_ID")
            .output()
            .unwrap()
    })
    .await
    .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(5), "{stderr}");
    assert!(stderr.contains(&expected), "{stderr}");
}

#[tokio::test]
async fn credentials_an_extension_provides_refused_are_named_with_the_cores_remedy() {
    let f = refusing_fixture().await;
    let libs = tempfile::tempdir().unwrap();
    let lib = libs.path().join("lib");
    secondary(&lib);
    f.control.launch.set_git_env(
        "local_operator",
        [("X_TEST_TOKEN".to_string(), "t".to_string())].into(),
        Some("a test token".into()),
    );

    let (status, body) = post_run(&f, &lib).await;
    assert_eq!(status, 201, "{body:#}");
    let run_id = body["run_id"].as_str().unwrap();
    let expected = format!(
        "The Run is refused: the credentials provided for the local operator (a test \
         token) were refused for {HOST} while cloning the secondary repository \
         https://{HOST}/acme/lib.git. Check that they still give access to {HOST}, then \
         try again."
    );
    let _ = failed_with(&f, run_id, &expected).await;
}
