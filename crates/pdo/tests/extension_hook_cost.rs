//! CORE-454: what a hook costs when N extensions are installed.
//!
//! The measure behind the deadlines of `installed/link.rs`, whose figures are
//! recorded in the ADR draft « une extension installée tourne dans son propre
//! process ». N fake installed extensions, each declaring `authorize` or not;
//! the time of one Operation (creating a Projet, which asks every extension
//! `authorize`) against a daemon with none. Run it with
//! `cargo test -p pdo-daemon --test it extension_hook_cost -- --nocapture` to
//! read the table; the assertions are loose on purpose (a loaded machine), they
//! only catch a hook that became expensive by an order of magnitude.

use std::time::{Duration, Instant};

use serde_json::json;

use crate::common::TestDaemon;
use crate::extension_installed::{install, stage, staging_area};

const OPERATIONS: usize = 60;

async fn median_operation(daemon: &TestDaemon) -> Duration {
    let client = reqwest::Client::new();
    let mut times = Vec::new();
    for n in 0..OPERATIONS + 5 {
        let started = Instant::now();
        let response = client
            .post(format!("{}/projects", daemon.url()))
            .json(&json!({ "name": format!("P{n}") }))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 201);
        if n >= 5 {
            times.push(started.elapsed());
        }
    }
    times.sort();
    times[times.len() / 2]
}

/// A daemon with `n` fake extensions installed, each declaring `hooks`.
async fn daemon_with(n: usize, hooks: &str) -> (TestDaemon, tempfile::TempDir) {
    let daemon = TestDaemon::spawn_with_extensions(|_| Ok(()), vec![])
        .await
        .unwrap();
    let area = staging_area();
    for i in 0..n {
        let id = format!("fake{i}");
        let folder = stage(
            area.path(),
            &id,
            "fake_extension",
            &[("FAKE_ID", &id), ("FAKE_HOOKS", hooks)],
        );
        let (status, body) = install(&daemon, &folder).await;
        assert_eq!(status, 201, "{body}");
    }
    (daemon, area)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_cost_of_a_hook_with_n_installed_extensions() {
    let (baseline_daemon, _keep) = daemon_with(0, "").await;
    let baseline = median_operation(&baseline_daemon).await;
    eprintln!("hook cost, median of {OPERATIONS} Operations (create a Projet)");
    eprintln!("  0 extensions: {baseline:?}");
    for n in [1usize, 5, 10] {
        for (label, hooks) in [
            ("declaring authorize", "authorize"),
            ("declaring on_event only", "on_event"),
        ] {
            let (daemon, _area) = daemon_with(n, hooks).await;
            let median = median_operation(&daemon).await;
            let extra = median.saturating_sub(baseline);
            eprintln!(
                "  {n:>2} extensions {label:<24}: {median:?} (+{extra:?}, {:?} per extension)",
                extra / n as u32
            );
            if hooks == "authorize" {
                assert!(
                    extra < Duration::from_millis(30) * n as u32,
                    "{n} extensions asked `authorize` add {extra:?} to an Operation"
                );
            } else {
                assert!(
                    extra < Duration::from_millis(5) * n as u32 + Duration::from_millis(10),
                    "{n} extensions that did not declare it still add {extra:?} to an Operation"
                );
            }
        }
    }
}
