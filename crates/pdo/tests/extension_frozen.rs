//! CORE-458, the contract test: a frozen extension per living major of the
//! Version de contrat, kept as it was built (`tests/frozen/contract-<N>/`, its
//! recipe beside it), replays its hooks, its Host calls and its screen against
//! the real daemon. Removing or renaming something it uses fails here, and the
//! way out is a new major, not an edit of the fixture.
//!
//! The extension is played by `examples/frozen_extension.rs`, which has none of
//! the core's types: the daemon's requests are checked for the fields the
//! extension reads, the answers are the recorded JSON, the Host is called with
//! recorded JSON.

use std::path::PathBuf;

use serde_json::{json, Value};

use crate::common::TestDaemon;
use crate::extension_installed::{extensions, get, install, json, stage, staging_area};

/// The frozen extensions, one per living major. Add the next major's here
/// (`tests/frozen/contract-1/recipe.md`, « Freezing the next major »).
const FROZEN: &[(u32, &str)] = &[(1, "contract-1")];

fn fixture(folder: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/frozen")
        .join(folder)
}

async fn daemon() -> TestDaemon {
    TestDaemon::spawn_with_extensions(|_| Ok(()), Vec::new())
        .await
        .unwrap()
}

async fn post(daemon: &TestDaemon, path: &str, body: Value) -> u16 {
    reqwest::Client::new()
        .post(format!("{}{path}", daemon.url()))
        .json(&body)
        .send()
        .await
        .unwrap()
        .status()
        .as_u16()
}

/// Install the frozen extension of `folder` and wait until it runs.
async fn install_frozen(daemon: &TestDaemon, folder: &str) -> tempfile::TempDir {
    let area = staging_area();
    let dir = fixture(folder);
    let staged = stage(
        area.path(),
        "frozen",
        "frozen_extension",
        &[("FROZEN_DIR", dir.to_str().unwrap())],
    );
    let (status, body) = install(daemon, &staged).await;
    assert_eq!(status, 201, "{folder}: {body}");
    area
}

#[tokio::test(flavor = "multi_thread")]
async fn every_frozen_major_the_daemon_runs_installs_and_shows_its_screen() {
    for (major, folder) in FROZEN {
        assert!(
            *major >= pdo::extension_api::OLDEST_ACCEPTED_MAJOR
                && *major <= pdo::extension_api::CONTRACT_MAJOR,
            "{folder} is of a major this PDO no longer runs: delete it (its recipe says how)"
        );
        let daemon = daemon().await;
        let _area = install_frozen(&daemon, folder).await;

        let listed = extensions(&daemon).await;
        assert_eq!(listed[0]["id"], "frozen", "{listed}");
        assert_eq!(listed[0]["state"], "running", "{listed}");

        // The screen: declared in the index, its bundle served as built.
        let index = daemon.get_json("/ext").await;
        let entry = index
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["id"] == "frozen")
            .unwrap_or_else(|| panic!("{folder}: not in the index: {index}"));
        assert_eq!(entry["ui"]["bundle_url"], "/ext/frozen/ui.js", "{entry}");
        assert!(
            entry["ui"]["contributions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c["location"] == "topbar/end" && c["component"] == "Home"),
            "{folder}: the page it declares is gone: {entry}"
        );
        let (status, bundle) = get(&daemon, "/ext/frozen/ui.js").await;
        assert_eq!(status, 200);
        assert_eq!(
            bundle,
            std::fs::read_to_string(fixture(folder).join("ui.js")).unwrap(),
            "{folder}: the bundle is not served as it was built"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn every_frozen_major_replays_its_hooks_with_the_fields_it_reads() {
    for (_, folder) in FROZEN {
        let daemon = daemon().await;
        let _area = install_frozen(&daemon, folder).await;
        // authorize, on_create and on_event: a creation; display_name: who am I.
        assert_eq!(
            post(&daemon, "/projects", json!({ "name": "Frozen" })).await,
            201
        );
        let (status, me) = get(&daemon, "/actors/me").await;
        let me = json(&me);
        assert_eq!(status, 200, "{me}");

        let mut seen;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let (_, text) = get(&daemon, "/ext/frozen/seen").await;
            seen = json(&text);
            let called: Vec<&str> = seen
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|s| s["hook"].as_str())
                .collect();
            if ["authorize", "on_create", "display_name", "on_event"]
                .iter()
                .all(|hook| called.contains(hook))
            {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "{folder}: hooks called: {called:?}"
            );
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        for call in seen.as_array().unwrap() {
            assert_eq!(
                call["missing"],
                json!([]),
                "{folder}: a field the frozen extension reads is gone from the {} request: {}",
                call["hook"],
                call["request"]
            );
        }
        // Its answers still count: `authorize` allowed the creation (201 above),
        // and `display_name` answered nobody.
        assert_eq!(me["display"], Value::Null, "{me}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn every_frozen_major_replays_its_host_calls() {
    for (_, folder) in FROZEN {
        let daemon = daemon().await;
        let _area = install_frozen(&daemon, folder).await;
        let (status, text) = get(&daemon, "/ext/frozen/host").await;
        assert_eq!(status, 200, "{text}");
        let answers = json(&text);
        let recorded: Value =
            serde_json::from_slice(&std::fs::read(fixture(folder).join("extension.json")).unwrap())
                .unwrap();
        assert_eq!(
            answers.as_array().unwrap().len(),
            recorded["host_calls"].as_array().unwrap().len(),
            "{answers}"
        );
        for answer in answers.as_array().unwrap() {
            assert_eq!(
                answer["status"], 200,
                "{folder}: the Host refused the recorded call `{}`: {answer}",
                answer["name"]
            );
            assert_eq!(
                answer["missing"],
                json!([]),
                "{folder}: `{}` no longer answers a field the frozen extension reads: {answer}",
                answer["name"]
            );
        }
        let by_name = |name: &str| {
            answers
                .as_array()
                .unwrap()
                .iter()
                .find(|a| a["name"] == name)
                .unwrap()["answer"]
                .clone()
        };
        assert_eq!(by_name("authorize"), json!({ "decision": "allow" }));
        assert!(by_name("public_url").is_string());
        assert!(by_name("catalogue").is_array());

        // The Host's `authorize` asked the extensions, itself included.
        let (_, text) = get(&daemon, "/ext/frozen/seen").await;
        assert!(
            json(&text)
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["hook"] == "authorize"),
            "{folder}: the Host's authorize did not reach the extension's hook"
        );
    }
}
