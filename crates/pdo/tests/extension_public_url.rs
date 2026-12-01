//! API 0.40 — `Host::public_url`: an extension reads the instance's Public
//! URL, on a real daemon serving the test extension, by its route and by its
//! command line (`pdo ext test public-url`), the real `pdo` binary in a
//! subprocess. The setting changed is read at the next call, without a
//! restart; cleared, the machine's address answers again.

use std::process::Command;

use pdo::extension_api::Extension;
use serde_json::{json, Value};

use crate::common::TestDaemon;
use crate::test_extension::{Refusal, TestExtension};

async fn daemon() -> TestDaemon {
    let (ext, _control) = TestExtension::new(Refusal::Nothing);
    let extensions: Vec<Box<dyn Extension>> = vec![Box::new(ext)];
    TestDaemon::spawn_with_extensions(|_| Ok(()), extensions)
        .await
        .unwrap()
}

async fn route(daemon: &TestDaemon) -> String {
    let body: Value = reqwest::get(format!("{}/ext/test/public-url", daemon.url()))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    body["public_url"].as_str().unwrap().to_string()
}

/// `pdo ext test public-url`, its stdout, without any `PDO_*` of the caller.
async fn command(daemon: &TestDaemon) -> String {
    let url = daemon.url();
    tokio::task::spawn_blocking(move || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_pdo"));
        cmd.args(["ext", "test", "public-url"]);
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("PDO_") {
                cmd.env_remove(key);
            }
        }
        let output = cmd.env("PDO_DAEMON_URL", &url).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    })
    .await
    .unwrap()
}

async fn set_public_url(daemon: &TestDaemon, url: &str) {
    let response = reqwest::Client::new()
        .put(format!("{}/settings", daemon.url()))
        .json(&json!({ "public_url": url }))
        .send()
        .await
        .unwrap();
    assert!(response.status().is_success(), "{}", response.status());
}

#[tokio::test]
async fn an_extension_reads_the_public_url_fresh_at_each_call() {
    let daemon = daemon().await;
    // The test daemon listens on the loopback: the machine's address is
    // `localhost`, on its port.
    let machine = format!("http://localhost:{}", daemon.addr.port());
    assert_eq!(route(&daemon).await, machine);
    assert_eq!(command(&daemon).await, format!("{machine}\n"));

    // Stored with a trailing `/`: answered without it, at once.
    set_public_url(&daemon, "https://pdo.example.net/").await;
    assert_eq!(route(&daemon).await, "https://pdo.example.net");
    assert_eq!(command(&daemon).await, "https://pdo.example.net\n");

    set_public_url(&daemon, "").await;
    assert_eq!(route(&daemon).await, machine);
}
