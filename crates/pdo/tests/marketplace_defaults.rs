//! CORE-476: the Sources par défaut a Distribution declares when it composes
//! its `pdo`. An instance lists them from its first start, installs nothing,
//! and remembers which it offered: a removed default stays removed, a default a
//! later version adds arrives. No network: the defaults are fake Sources on
//! localhost (`marketplace.rs`).

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use pdo::{Config, DaemonConfig};
use serde_json::{json, Value};

use crate::cli_operator::pdo_in;
use crate::common::TestDaemon;
use crate::marketplace::{add_source, release, send, FakeSource, Publish, ENV};

/// One instance: its repo root and its home survive the daemons started over it.
struct Instance {
    _dir: tempfile::TempDir,
    repo: PathBuf,
    home: PathBuf,
}

impl Instance {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        let home = dir.path().join("home");
        std::fs::create_dir_all(&repo).unwrap();
        Self {
            _dir: dir,
            repo,
            home,
        }
    }

    /// Start a daemon over this instance, composed with `defaults`, reading
    /// `source` in place of GitHub.
    async fn start(&self, source: &FakeSource, defaults: &[&str]) -> TestDaemon {
        let _env = ENV.lock().await;
        std::env::set_var("PDO_EXTENSION_SOURCE_API", &source.base);
        std::env::set_var("PDO_EXTENSION_SOURCE_RAW", &source.base);
        let daemon = TestDaemon::spawn_at_in_home_offering(
            &self.repo,
            &self.home,
            vec![],
            defaults.iter().map(|d| d.to_string()).collect(),
        )
        .await
        .unwrap();
        std::env::remove_var("PDO_EXTENSION_SOURCE_API");
        std::env::remove_var("PDO_EXTENSION_SOURCE_RAW");
        daemon
    }
}

async fn sources(daemon: &TestDaemon) -> Vec<(String, bool)> {
    let (status, body) = send(daemon, "GET", "/extension-sources", None).await;
    assert_eq!(status, 200, "{body}");
    body.as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["repo"].as_str().unwrap().to_string(),
                s["default"].as_bool().unwrap(),
            )
        })
        .collect()
}

fn named(list: &[(&str, bool)]) -> Vec<(String, bool)> {
    list.iter().map(|(r, d)| (r.to_string(), *d)).collect()
}

/// A fake Source with `acme/tools` publishing `demo`, and `acme/more` publishing `other`.
async fn two_sources() -> FakeSource {
    let source = FakeSource::start().await;
    source.repo("acme/tools", |r| {
        r.releases = vec![release("v1", &[Publish::new("demo", "1.0.0")])];
    });
    source.repo("acme/more", |r| {
        r.releases = vec![release("v1", &[Publish::new("other", "1.0.0")])];
    });
    source
}

#[tokio::test(flavor = "multi_thread")]
async fn a_fresh_instance_lists_its_defaults_marked_and_installs_nothing() {
    let source = two_sources().await;
    let instance = Instance::new();

    let daemon = instance.start(&source, &["acme/tools"]).await;

    assert_eq!(sources(&daemon).await, named(&[("acme/tools", true)]));
    let (_, market) = send(&daemon, "GET", "/marketplace", None).await;
    let demo = &market["extensions"][0];
    assert_eq!(
        (demo["id"].as_str(), demo["source"].as_str()),
        (Some("demo"), Some("acme/tools"))
    );
    assert!(demo.get("installed").is_none(), "nothing is installed");
    let (_, installed) = send(&daemon, "GET", "/installed-extensions", None).await;
    assert!(
        !installed
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["kind"] == "installed"),
        "{installed}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_removed_default_stays_removed_and_comes_back_by_hand_as_an_ordinary_source() {
    let source = two_sources().await;
    let instance = Instance::new();
    {
        let first = instance.start(&source, &["acme/tools"]).await;
        let (status, _) = send(&first, "DELETE", "/extension-sources/acme%2Ftools", None).await;
        assert_eq!(status, 204);
    }

    // A restart, then an update whose list adds a default.
    let second = instance.start(&source, &["acme/tools"]).await;
    assert!(sources(&second).await.is_empty());
    drop(second);
    let updated = instance.start(&source, &["acme/tools", "acme/more"]).await;
    assert_eq!(sources(&updated).await, named(&[("acme/more", true)]));

    let (status, added) = add_source(&updated, "acme/tools").await;
    assert_eq!((status, &added["default"]), (201, &json!(false)), "{added}");
    drop(updated);
    let again = instance.start(&source, &["acme/tools", "acme/more"]).await;
    assert_eq!(
        sources(&again).await,
        named(&[("acme/more", true), ("acme/tools", false)])
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_instance_from_a_version_without_defaults_keeps_its_sources_and_gets_the_defaults() {
    let source = two_sources().await;
    let instance = Instance::new();
    {
        let before = instance.start(&source, &[]).await;
        add_source(&before, "acme/more").await;
    }

    let after = instance.start(&source, &["acme/more", "acme/tools"]).await;

    assert_eq!(
        sources(&after).await,
        named(&[("acme/more", false), ("acme/tools", true)]),
        "the Source added by hand stays the Administrator's"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unreachable_default_shows_its_error_and_blocks_nothing() {
    let source = two_sources().await;
    source.repo("acme/down", |r| r.broken = Some(503));
    let instance = Instance::new();

    let daemon = instance.start(&source, &["acme/down", "acme/tools"]).await;

    let (_, listed) = send(&daemon, "GET", "/extension-sources", None).await;
    let down = &listed[0];
    assert_eq!(
        (down["repo"].as_str(), down["default"].as_bool()),
        (Some("acme/down"), Some(true))
    );
    assert!(down["error"].is_string(), "{listed}");
    let (_, market) = send(&daemon, "GET", "/marketplace", None).await;
    assert_eq!(market["extensions"][0]["id"], "demo");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_cli_marks_a_default_in_its_lines_and_its_json() {
    let source = two_sources().await;
    let instance = Instance::new();
    let daemon = instance.start(&source, &["acme/tools"]).await;
    let url = daemon.url();
    let cwd = PathBuf::from(".");

    let listed = pdo_in(&url, &cwd, &["ext", "source", "list", "--json"])
        .await
        .json();
    assert_eq!(listed[0]["default"], json!(true));
    let lines = pdo_in(&url, &cwd, &["ext", "source", "list"]).await;
    assert!(
        lines.ok().starts_with("acme/tools (default)\t"),
        "{}",
        lines.ok()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_test_daemon_lists_no_default() {
    let daemon = TestDaemon::spawn_with_extensions(|_| Ok(()), vec![])
        .await
        .unwrap();
    let (_, listed) = send(&daemon, "GET", "/extension-sources", None).await;
    assert_eq!(listed, json!([]));
}

// ---- through `pdo::serve`, as a Distribution composes it ---------------------------

fn quiet(home: &Path) -> DaemonConfig {
    DaemonConfig {
        sandbox_home_override: Some(home.to_path_buf()),
        tmux_cmd_override: Some("exec sleep 600".to_string()),
        run_update_check_loop: false,
        run_trigger_scheduler_loop: false,
        price_refresh_at_boot: false,
        nested_daemon: true,
        ..DaemonConfig::default()
    }
}

fn config(instance: &Instance) -> Config {
    Config::new(SocketAddr::from(([127, 0, 0, 1], 0)), &instance.repo)
        .with_daemon_config(quiet(&instance.home))
}

async fn listed_by(daemon: &pdo::Daemon) -> Value {
    reqwest::get(format!("http://{}/extension-sources", daemon.addr()))
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_distribution_declares_its_defaults_when_it_composes_its_pdo() {
    let source = two_sources().await;
    let instance = Instance::new();
    let mirror = source.mirror_address("tools");
    source.repo("mirror/tools", |r| {
        r.releases = vec![release("v1", &[Publish::new("demo", "1.0.0")])];
    });

    let daemon = pdo::serve(
        config(&instance).with_default_sources([mirror.as_str()]),
        vec![],
    )
    .await
    .unwrap();

    let listed = listed_by(&daemon).await;
    assert_eq!(
        (listed[0]["repo"].as_str(), listed[0]["default"].as_bool()),
        (Some(mirror.as_str()), Some(true)),
        "{listed}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_default_that_is_not_a_source_refuses_the_start() {
    let instance = Instance::new();

    let refused = pdo::serve(
        config(&instance).with_default_sources(["ftp://nope"]),
        vec![],
    )
    .await
    .err()
    .expect("refused");

    assert!(
        format!("{refused:#}").contains("`ftp://nope`"),
        "{refused:#}"
    );
}

#[test]
fn pdo_lists_its_public_repository_by_default() {
    assert_eq!(pdo::DEFAULT_EXTENSION_SOURCES, ["Loulen/pdo-extensions"]);
}
