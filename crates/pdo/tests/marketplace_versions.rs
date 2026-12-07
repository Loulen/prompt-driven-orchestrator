//! CORE-457 against the real daemon and a fake Source: update, choose a
//! version, roll back, remove, keep or purge the data. Same fake Source as
//! `marketplace.rs`; the extension is the test executable behind a script.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::cli_operator::pdo_in;
use crate::common::TestDaemon;
use crate::extension_installed::{alive, extensions, get as http_get, json as parse};
use crate::marketplace::{
    add_source, daemon_reading, install_body, installed_ids, listing, release, send, FakeSource,
    Publish,
};
use crate::test_extension::Refusal;

fn switch_body(version: &str, confirmed: bool) -> Value {
    json!({"source": "acme/tools", "id": "demo", "version": version, "confirmed": confirmed})
}

/// A Source publishing `demo` 0.1.0 and 0.2.0, the daemon reading it, and 0.1.0 installed.
async fn demo_at_0_1_0() -> (FakeSource, TestDaemon) {
    let source = FakeSource::start().await;
    source.repo("acme/tools", |r| {
        r.releases = vec![
            release("v0.2.0", &[Publish::new("demo", "0.2.0")]),
            release("v0.1.0", &[Publish::new("demo", "0.1.0")]),
        ];
    });
    let daemon = daemon_reading(&source, Refusal::Nothing).await;
    add_source(&daemon, "acme/tools").await;
    let (status, body) = send(
        &daemon,
        "POST",
        "/marketplace/install",
        Some(install_body("acme/tools", "demo", "0.1.0", true)),
    )
    .await;
    assert_eq!(status, 201, "{body}");
    (source, daemon)
}

async fn demo(daemon: &TestDaemon) -> Value {
    extensions(daemon)
        .await
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == "demo")
        .cloned()
        .unwrap_or(Value::Null)
}

async fn data_dir(daemon: &TestDaemon) -> Value {
    let (status, text) = http_get(daemon, "/ext/demo/data-dir").await;
    assert_eq!(status, 200, "{text}");
    parse(&text)
}

fn bin(daemon: &TestDaemon) -> PathBuf {
    daemon.home().join(".pdo/extension-bin/demo")
}

fn data(daemon: &TestDaemon) -> PathBuf {
    daemon.home().join(".pdo/extensions/demo")
}

async fn market_listing(daemon: &TestDaemon) -> Value {
    let (_, market) = send(daemon, "GET", "/marketplace", None).await;
    listing(&market, "demo").clone()
}

// ---- update ------------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn a_newer_version_is_offered_and_nothing_updates_by_itself() {
    let (_source, daemon) = demo_at_0_1_0().await;

    let shown = market_listing(&daemon).await;

    assert_eq!(shown["installed"]["version"], "0.1.0");
    assert_eq!(shown["installed"]["update_available"], "0.2.0");
    assert_eq!(demo(&daemon).await["version"], "0.1.0");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_update_swaps_the_process_on_the_same_data_and_keeps_the_old_version_on_disk() {
    let (_source, daemon) = demo_at_0_1_0().await;
    let before = demo(&daemon).await;
    let old_pid = before["pid"].as_u64().unwrap();
    let folder = data_dir(&daemon).await;
    std::fs::write(data(&daemon).join("note.txt"), "kept").unwrap();

    let (status, view) = send(
        &daemon,
        "POST",
        "/marketplace/update",
        Some(switch_body("0.2.0", false)),
    )
    .await;

    assert_eq!(status, 200, "{view}");
    assert_eq!(
        (view["version"].as_str(), view["state"].as_str()),
        (Some("0.2.0"), Some("running"))
    );
    let after = demo(&daemon).await;
    assert_eq!(after["version"], "0.2.0");
    assert_ne!(after["pid"].as_u64().unwrap(), old_pid, "a new process");
    assert!(!alive(old_pid), "the old process stopped");
    assert_eq!(data_dir(&daemon).await, folder, "the same data folder");
    assert_eq!(
        std::fs::read_to_string(data(&daemon).join("note.txt")).unwrap(),
        "kept"
    );
    assert!(
        bin(&daemon).join("0.1.0/extension").is_file(),
        "the previous version stays"
    );
    let shown = market_listing(&daemon).await;
    assert!(shown["installed"]["update_available"].is_null(), "{shown}");
    assert_eq!(shown["versions"][1]["on_disk"], true, "{shown}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_version_that_fails_its_checks_leaves_the_previous_one_running_with_the_reason() {
    let source = FakeSource::start().await;
    let mut liar = Publish::new("demo", "0.2.0");
    liar.declares_version = Some("9.9.9");
    source.repo("acme/tools", |r| {
        r.releases = vec![
            release("v0.2.0", &[liar]),
            release("v0.1.0", &[Publish::new("demo", "0.1.0")]),
        ];
    });
    let daemon = daemon_reading(&source, Refusal::Nothing).await;
    add_source(&daemon, "acme/tools").await;
    send(
        &daemon,
        "POST",
        "/marketplace/install",
        Some(install_body("acme/tools", "demo", "0.1.0", true)),
    )
    .await;
    let pid = demo(&daemon).await["pid"].as_u64().unwrap();

    let (status, body) = send(
        &daemon,
        "POST",
        "/marketplace/update",
        Some(switch_body("0.2.0", false)),
    )
    .await;

    assert_eq!(
        (status, body["error"].as_str()),
        (422, Some("update_refused")),
        "{body}"
    );
    let message = body["message"].as_str().unwrap();
    assert_eq!(
        message,
        "0.2.0 was refused: the executable declares the version `9.9.9`, the index says \
         `0.2.0`. The previous version, 0.1.0, was kept.",
        "one \"refused\", then why"
    );
    let still = demo(&daemon).await;
    assert_eq!(
        (still["version"].as_str(), still["state"].as_str()),
        (Some("0.1.0"), Some("running"))
    );
    assert_eq!(
        still["pid"].as_u64().unwrap(),
        pid,
        "the process was never touched"
    );
    assert!(!bin(&daemon).join("0.2.0").exists(), "nothing of it stays");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_version_that_cannot_start_leaves_the_previous_one_running_again() {
    let source = FakeSource::start().await;
    let mut broken = Publish::new("demo", "0.2.0");
    broken.exits_at_start = true;
    source.repo("acme/tools", |r| {
        r.releases = vec![
            release("v0.2.0", &[broken]),
            release("v0.1.0", &[Publish::new("demo", "0.1.0")]),
        ];
    });
    let daemon = daemon_reading(&source, Refusal::Nothing).await;
    add_source(&daemon, "acme/tools").await;
    send(
        &daemon,
        "POST",
        "/marketplace/install",
        Some(install_body("acme/tools", "demo", "0.1.0", true)),
    )
    .await;

    let (status, body) = send(
        &daemon,
        "POST",
        "/marketplace/update",
        Some(switch_body("0.2.0", false)),
    )
    .await;

    assert_eq!(
        (status, body["error"].as_str()),
        (422, Some("update_refused")),
        "{body}"
    );
    let still = demo(&daemon).await;
    assert_eq!(
        (still["version"].as_str(), still["state"].as_str()),
        (Some("0.1.0"), Some("running")),
        "{still}"
    );
    assert_eq!(
        data_dir(&daemon).await,
        json!(data(&daemon).display().to_string())
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_corrupt_download_is_refused_and_the_previous_version_runs() {
    let source = FakeSource::start().await;
    let mut corrupt = Publish::new("demo", "0.2.0");
    corrupt.corrupt = Some(b"not the executable".to_vec());
    source.repo("acme/tools", |r| {
        r.releases = vec![
            release("v0.2.0", &[corrupt]),
            release("v0.1.0", &[Publish::new("demo", "0.1.0")]),
        ];
    });
    let daemon = daemon_reading(&source, Refusal::Nothing).await;
    add_source(&daemon, "acme/tools").await;
    send(
        &daemon,
        "POST",
        "/marketplace/install",
        Some(install_body("acme/tools", "demo", "0.1.0", true)),
    )
    .await;

    let (status, body) = send(
        &daemon,
        "POST",
        "/marketplace/update",
        Some(switch_body("0.2.0", false)),
    )
    .await;

    assert_eq!(
        (status, body["error"].as_str()),
        (422, Some("download_mismatch")),
        "{body}"
    );
    assert_eq!(demo(&daemon).await["version"], "0.1.0");
}

// ---- choose a version ---------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn a_roll_back_asks_first_and_needs_no_download_once_the_version_is_on_disk() {
    let (source, daemon) = demo_at_0_1_0().await;
    send(
        &daemon,
        "POST",
        "/marketplace/update",
        Some(switch_body("0.2.0", false)),
    )
    .await;
    // The Source goes down: only what is on disk can be chosen now.
    source.repo("acme/tools", |r| r.broken = Some(500));

    let (status, body) = send(
        &daemon,
        "POST",
        "/marketplace/update",
        Some(switch_body("0.1.0", false)),
    )
    .await;
    assert_eq!(
        (status, body["error"].as_str()),
        (422, Some("consequences_to_confirm")),
        "{body}"
    );
    assert_eq!(
        body["consequences"],
        json!(["Content written by 0.2.0 may not read in 0.1.0."])
    );
    assert_eq!(demo(&daemon).await["version"], "0.2.0", "nothing changed");

    let (status, view) = send(
        &daemon,
        "POST",
        "/marketplace/update",
        Some(switch_body("0.1.0", true)),
    )
    .await;
    assert_eq!(status, 200, "{view}");
    assert_eq!(demo(&daemon).await["version"], "0.1.0");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_version_the_instance_cannot_run_is_refused_with_the_reason() {
    let source = FakeSource::start().await;
    let mut newer = Publish::new("demo", "0.3.0");
    newer.contract = "99.0.0".into();
    source.repo("acme/tools", |r| {
        r.releases = vec![
            release("v0.3.0", &[newer]),
            release("v0.1.0", &[Publish::new("demo", "0.1.0")]),
        ];
    });
    let daemon = daemon_reading(&source, Refusal::Nothing).await;
    add_source(&daemon, "acme/tools").await;
    send(
        &daemon,
        "POST",
        "/marketplace/install",
        Some(install_body("acme/tools", "demo", "0.1.0", true)),
    )
    .await;

    let (status, body) = send(
        &daemon,
        "POST",
        "/marketplace/update",
        Some(switch_body("0.3.0", true)),
    )
    .await;
    assert_eq!(
        (status, body["error"].as_str()),
        (422, Some("incompatible_version")),
        "{body}"
    );

    let (status, body) = send(
        &daemon,
        "POST",
        "/marketplace/update",
        Some(switch_body("0.1.0", true)),
    )
    .await;
    assert_eq!(
        (status, body["error"].as_str()),
        (422, Some("invalid_request")),
        "already runs: {body}"
    );
    let (status, body) = send(
        &daemon,
        "POST",
        "/marketplace/update",
        Some(switch_body("7.7.7", true)),
    )
    .await;
    assert_eq!(
        (status, body["error"].as_str()),
        (404, Some("not_found")),
        "{body}"
    );
}

// ---- remove, keep, purge --------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn removing_keeps_the_data_and_reinstalling_finds_it() {
    let (_source, daemon) = demo_at_0_1_0().await;
    std::fs::write(data(&daemon).join("note.txt"), "kept").unwrap();

    let (status, _) = send(&daemon, "DELETE", "/installed-extensions/demo", None).await;
    assert_eq!(status, 204);

    assert!(demo(&daemon).await.is_null());
    assert!(!bin(&daemon).exists(), "the executables are gone");
    let shown = market_listing(&daemon).await;
    assert_eq!(
        shown["kept_data"]["path"],
        data(&daemon).display().to_string()
    );
    assert!(
        shown["kept_data"]["bytes"].as_u64().unwrap() >= 4,
        "{shown}"
    );
    let (status, _) = send(
        &daemon,
        "POST",
        "/marketplace/install",
        Some(install_body("acme/tools", "demo", "0.1.0", true)),
    )
    .await;
    assert_eq!(status, 201);
    assert_eq!(
        std::fs::read_to_string(data(&daemon).join("note.txt")).unwrap(),
        "kept"
    );
    assert!(
        market_listing(&daemon).await["kept_data"].is_null(),
        "installed: in use"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_purge_deletes_the_data_of_a_removed_extension_and_is_refused_while_installed() {
    let (_source, daemon) = demo_at_0_1_0().await;
    std::fs::write(data(&daemon).join("note.txt"), "kept").unwrap();

    let (status, body) = send(&daemon, "DELETE", "/installed-extensions/demo/data", None).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (409, Some("extension_installed")),
        "{body}"
    );
    assert!(data(&daemon).join("note.txt").is_file());

    send(&daemon, "DELETE", "/installed-extensions/demo", None).await;
    let (status, kept) = send(&daemon, "GET", "/installed-extensions/demo/data", None).await;
    assert_eq!(status, 200, "{kept}");
    let (status, deleted) = send(&daemon, "DELETE", "/installed-extensions/demo/data", None).await;
    assert_eq!(
        (status, &deleted["path"]),
        (200, &kept["path"]),
        "{deleted}"
    );
    assert!(!data(&daemon).exists());

    let (status, body) = send(&daemon, "DELETE", "/installed-extensions/demo/data", None).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (404, Some("no_data_kept")),
        "{body}"
    );
    send(
        &daemon,
        "POST",
        "/marketplace/install",
        Some(install_body("acme/tools", "demo", "0.1.0", true)),
    )
    .await;
    assert!(
        !data(&daemon).join("note.txt").exists(),
        "the content is gone"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_compiled_extension_has_no_data_to_purge() {
    let (_source, daemon) = demo_at_0_1_0().await;
    let (status, body) = send(&daemon, "DELETE", "/installed-extensions/test/data", None).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (409, Some("compiled_extension")),
        "compiled: {body}"
    );
}

// ---- an extension that answers authorization --------------------------------------------------

async fn rights_at_0_1_0() -> (FakeSource, TestDaemon) {
    let source = FakeSource::start().await;
    let rights = |version: &'static str| {
        let mut publish = Publish::new("demo", version);
        publish.hooks = Some(vec!["authorize"]);
        publish.declares_hooks = Some(vec!["authorize"]);
        publish
    };
    source.repo("acme/tools", |r| {
        r.releases = vec![
            release("v0.2.0", &[rights("0.2.0")]),
            release("v0.1.0", &[rights("0.1.0")]),
        ];
    });
    let daemon = daemon_reading(&source, Refusal::Nothing).await;
    add_source(&daemon, "acme/tools").await;
    let (status, body) = send(
        &daemon,
        "POST",
        "/marketplace/install",
        Some(install_body("acme/tools", "demo", "0.1.0", true)),
    )
    .await;
    assert_eq!(status, 201, "{body}");
    (source, daemon)
}

#[tokio::test(flavor = "multi_thread")]
async fn removing_or_replacing_an_extension_that_answers_authorization_names_the_consequence() {
    let (_source, daemon) = rights_at_0_1_0().await;
    assert_eq!(demo(&daemon).await["answers_rights"], true);
    assert_eq!(
        market_listing(&daemon).await["installed"]["answers_rights"],
        true
    );

    let (status, body) = send(
        &daemon,
        "POST",
        "/marketplace/update",
        Some(switch_body("0.2.0", false)),
    )
    .await;
    assert_eq!(
        (status, body["error"].as_str()),
        (422, Some("consequences_to_confirm")),
        "{body}"
    );
    assert_eq!(body["consequences"].as_array().unwrap().len(), 1);
    assert_eq!(demo(&daemon).await["version"], "0.1.0");
    let (status, _) = send(
        &daemon,
        "POST",
        "/marketplace/update",
        Some(switch_body("0.2.0", true)),
    )
    .await;
    assert_eq!(status, 200);

    let (status, body) = send(&daemon, "DELETE", "/installed-extensions/demo", None).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (422, Some("consequences_to_confirm")),
        "{body}"
    );
    assert!(!demo(&daemon).await.is_null(), "still installed");
    let (status, _) = send(
        &daemon,
        "DELETE",
        "/installed-extensions/demo?confirmed=true",
        None,
    )
    .await;
    assert_eq!(status, 204);
    assert!(demo(&daemon).await.is_null());
}

/// An update that adds a power the Administrator never confirmed asks first,
/// naming it; the CLI prints it and needs `--yes`.
#[tokio::test(flavor = "multi_thread")]
async fn an_update_that_starts_answering_authorization_names_it_and_asks_first() {
    let source = FakeSource::start().await;
    let mut more = Publish::new("demo", "0.2.0");
    more.hooks = Some(vec!["on_event", "authorize"]);
    more.declares_hooks = Some(vec!["on_event", "authorize"]);
    source.repo("acme/tools", |r| {
        r.releases = vec![
            release("v0.2.0", &[more]),
            release("v0.1.0", &[Publish::new("demo", "0.1.0")]),
        ];
    });
    let daemon = daemon_reading(&source, Refusal::Nothing).await;
    add_source(&daemon, "acme/tools").await;
    let (status, body) = send(
        &daemon,
        "POST",
        "/marketplace/install",
        Some(install_body("acme/tools", "demo", "0.1.0", true)),
    )
    .await;
    assert_eq!(status, 201, "{body}");
    let installed = &market_listing(&daemon).await["installed"];
    assert_eq!(
        installed["powers"]["lines"][0]["origin"], "on_event",
        "{installed}"
    );

    let (status, body) = send(
        &daemon,
        "POST",
        "/marketplace/update",
        Some(switch_body("0.2.0", false)),
    )
    .await;
    assert_eq!(
        (status, body["error"].as_str()),
        (422, Some("consequences_to_confirm")),
        "{body}"
    );
    assert_eq!(
        body["consequences"],
        json!(["0.2.0 does more than 0.1.0: Decides who may do what in every Projet (authorize)."])
    );
    assert_eq!(demo(&daemon).await["version"], "0.1.0");

    let url = daemon.url();
    let cwd = Path::new(".").to_path_buf();
    let unconfirmed = pdo_in(&url, &cwd, &["ext", "update", "demo"]).await;
    assert_eq!(unconfirmed.code, Some(1));
    assert!(
        unconfirmed.stderr.contains("(authorize)") && unconfirmed.stderr.contains("--yes"),
        "{}",
        unconfirmed.stderr
    );
    let updated = pdo_in(&url, &cwd, &["ext", "update", "demo", "--yes"]).await;
    assert!(
        updated.ok().contains("now runs 0.2.0"),
        "{}",
        updated.stdout
    );
    assert_eq!(demo(&daemon).await["answers_rights"], true);
}

// ---- the CLI ------------------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn the_cli_updates_rolls_back_removes_and_purges() {
    let (_source, daemon) = demo_at_0_1_0().await;
    let url = daemon.url();
    let cwd = Path::new(".").to_path_buf();

    let updated = pdo_in(&url, &cwd, &["ext", "update", "demo"]).await;
    assert!(
        updated.ok().contains("now runs 0.2.0"),
        "{}",
        updated.stdout
    );

    let unconfirmed = pdo_in(&url, &cwd, &["ext", "update", "demo", "--version", "0.1.0"]).await;
    assert_eq!(unconfirmed.code, Some(1));
    assert!(
        unconfirmed.stderr.contains("may not read") && unconfirmed.stderr.contains("--yes"),
        "{}",
        unconfirmed.stderr
    );
    // A script reads the same refusal as the daemon's body, on stdout.
    let unconfirmed = pdo_in(
        &url,
        &cwd,
        &["ext", "update", "demo", "--version", "0.1.0", "--json"],
    )
    .await;
    assert_eq!(unconfirmed.code, Some(1));
    assert!(unconfirmed.stderr.is_empty(), "{}", unconfirmed.stderr);
    let refusal: serde_json::Value = serde_json::from_str(&unconfirmed.stdout).unwrap();
    assert_eq!(refusal["error"], "consequences_to_confirm", "{refusal}");
    let rolled = pdo_in(
        &url,
        &cwd,
        &[
            "ext",
            "update",
            "demo",
            "--version",
            "0.1.0",
            "--yes",
            "--json",
        ],
    )
    .await
    .json();
    assert_eq!(rolled["version"], "0.1.0");

    // A refusal the CLI makes itself reads as JSON too.
    let ghost = pdo_in(&url, &cwd, &["ext", "update", "ghost", "--json"]).await;
    assert_eq!(ghost.code, Some(1));
    assert!(ghost.stderr.is_empty(), "{}", ghost.stderr);
    let refusal: serde_json::Value = serde_json::from_str(&ghost.stdout).unwrap();
    assert_eq!(refusal["error"], "extension_not_installed", "{refusal}");

    let nothing_newer = pdo_in(&url, &cwd, &["ext", "update", "demo", "--version", "0.1.0"]).await;
    assert_eq!(nothing_newer.code, Some(1), "already runs it");

    let removed = pdo_in(&url, &cwd, &["ext", "remove", "demo"]).await;
    assert!(removed.ok().contains("Its data is kept"));
    let dry = pdo_in(&url, &cwd, &["ext", "purge", "demo"]).await;
    assert_eq!(dry.code, Some(1));
    assert!(
        dry.stderr.contains("--yes") && dry.stderr.contains("would delete"),
        "{}",
        dry.stderr
    );
    assert!(data(&daemon).is_dir());
    let purged = pdo_in(&url, &cwd, &["ext", "purge", "demo", "--yes"]).await;
    assert!(purged.ok().contains("is deleted"), "{}", purged.stdout);
    assert!(!data(&daemon).exists());
    assert!(installed_ids(&extensions(&daemon).await).is_empty());
}
