//! CORE-458 against the real daemon: the Version de contrat is exposed (API,
//! CLI), and one rule decides whether an extension installs, the same from
//! the screen's API and from the CLI, saying which side is too old.

use serde_json::json;

use crate::cli_operator::pdo_in;
use crate::common::TestDaemon;
use crate::extension_installed::{extensions, install, stage, staging_area};
use pdo::extension_api::{CONTRACT_VERSION, OLDEST_ACCEPTED_MAJOR};

async fn daemon() -> TestDaemon {
    TestDaemon::spawn_with_extensions(|_| Ok(()), Vec::new())
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_instance_exposes_its_contract_version_to_the_api_and_the_cli() {
    let daemon = daemon().await;
    let expected = json!({
        "contract": CONTRACT_VERSION.to_string(),
        "oldest_major": OLDEST_ACCEPTED_MAJOR,
    });
    assert_eq!(
        daemon.get_json("/installed-extensions/contract").await,
        expected
    );

    let area = staging_area();
    let url = daemon.url();
    let json = pdo_in(&url, area.path(), &["ext", "contract", "--json"])
        .await
        .json();
    assert_eq!(json, expected);
    let text = pdo_in(&url, area.path(), &["ext", "contract"]).await;
    assert!(
        text.ok()
            .starts_with(&format!("Extension API {CONTRACT_VERSION}")),
        "{}",
        text.stdout
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_extension_is_accepted_or_refused_by_the_one_rule_saying_which_side_is_too_old() {
    let daemon = daemon().await;
    let area = staging_area();
    let major = CONTRACT_VERSION.major;
    let minor = CONTRACT_VERSION.minor;
    // (its contract, accepted, what the refusal says)
    let cases = [
        (format!("{major}.{minor}"), true, ""),
        (
            format!("{major}.{}", minor + 1),
            false,
            "this PDO is too old",
        ),
        (format!("{}.0", major + 1), false, "this PDO is too old"),
        ("0.9".to_string(), false, "the extension is too old"),
        ("none".to_string(), false, "the extension is too old"),
    ];
    for (n, (contract, accepted, says)) in cases.iter().enumerate() {
        let folder = stage(
            area.path(),
            &format!("c{n}"),
            "fake_extension",
            &[
                ("FAKE_ID", &format!("built-{n}")),
                ("FAKE_CONTRACT", contract),
            ],
        );
        let (status, body) = install(&daemon, &folder).await;
        if *accepted {
            assert_eq!(status, 201, "{contract}: {body}");
        } else {
            assert_eq!(status, 422, "{contract}: {body}");
            assert_eq!(body["error"], "invalid_extension", "{contract}: {body}");
            let message = body["message"].as_str().unwrap();
            assert!(message.contains(says), "{contract}: {message}");
        }
    }
    // Only the accepted one stayed.
    let listed = extensions(&daemon).await;
    assert_eq!(listed.as_array().unwrap().len(), 1, "{listed}");
    assert_eq!(listed[0]["id"], "built-0");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_cli_refuses_a_newer_contract_with_the_same_reason() {
    let daemon = daemon().await;
    let area = staging_area();
    let newer = format!("{}.0", CONTRACT_VERSION.major + 1);
    let folder = stage(
        area.path(),
        "newer",
        "fake_extension",
        &[("FAKE_CONTRACT", &newer)],
    );
    let out = pdo_in(
        &daemon.url(),
        area.path(),
        &["ext", "install", "--file", folder.to_str().unwrap()],
    )
    .await;
    assert_eq!(out.code, Some(1), "{}", out.stderr);
    assert!(
        out.stderr
            .contains(&format!("built for extension API {newer}"))
            && out.stderr.contains("this PDO is too old"),
        "{}",
        out.stderr
    );
    assert_eq!(extensions(&daemon).await.as_array().unwrap().len(), 0);
}
