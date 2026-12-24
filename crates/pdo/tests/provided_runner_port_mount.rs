//! A mount de port of a Run on a provided Runner (CORE-594): the app listens
//! on the Runner's loopback, and the daemon reaches it over the link the
//! Runner opened (the port stream of the runner contract), never over its
//! own loopback:
//!
//! - HTTP, a body of several MiB both ways, and a WebSocket cross it;
//! - nothing listening there is a 502 naming the port and the Runner;
//! - the link cut, a 502 says the Runner is disconnected; back, the app is
//!   back on the same link, without a new mount;
//! - a Runner of an older `pdo`, without port streams, is a 502 that says so.

use std::path::Path;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

use crate::common::TestDaemon;
use crate::port_mounts::{big_byte, client_for, enter, origin, silent_port, start_app, BIG_BYTES};
use crate::provided_runner::{create_run, fixture, script, wait_for, Fixture};
use crate::test_extension::runners::{RunnerSetup, RUNNER, RUNNER_NAME};

/// Node `a` mounts each `(name, port)`, then waits for `go` to end.
fn mounting(mounts: &[(&str, u16)], go: &Path) -> String {
    let mut body = String::from("#!/usr/bin/env bash\nset -u\n");
    for (name, port) in mounts {
        body.push_str(&format!(
            "pdo page mount {name} --port {port} >> mount.out 2>&1; echo \"{name}=$?\" >> codes\n"
        ));
    }
    body.push_str(&format!(
        "for _ in $(seq 1800); do [ -e '{}' ] && break; sleep 0.1; done\n\
         cat codes mount.out > \"$PDO_OUTPUT_OUT\"\nrm -f codes mount.out\n",
        go.display()
    ));
    body
}

/// A Run whose node `a` mounted `mounts` and holds them while it runs.
async fn mounted(
    mounts: &[(&str, u16)],
    go: &Path,
    tweak: impl FnOnce(&mut RunnerSetup),
) -> (Fixture, String) {
    let f = fixture([mounting(mounts, go), script("b")], tweak).await;
    let run_id = create_run(&f.daemon).await;
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let pages = f.daemon.get_json("/pages").await;
        let names: Vec<&str> = pages
            .as_array()
            .map(|p| p.iter().filter_map(|p| p["name"].as_str()).collect())
            .unwrap_or_default();
        if mounts.iter().all(|(name, _)| names.contains(name)) {
            for page in pages.as_array().unwrap() {
                assert_eq!(page["run_id"], run_id.as_str(), "{page:#}");
            }
            break;
        }
        if Instant::now() > deadline {
            let run = f.daemon.get_json(&format!("/runs/{run_id}")).await;
            panic!("never mounted: {pages:#} {run:#}");
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    (f, run_id)
}

/// `path` of the mount `name`, entered through PDO first.
async fn get(daemon: &TestDaemon, name: &str, path: &str) -> reqwest::Response {
    let host = format!("{name}.pages.localhost");
    let cookie = enter(daemon, name).await;
    client_for(daemon, &host)
        .get(format!("{}{path}", origin(daemon, &host)))
        .header("cookie", cookie)
        .send()
        .await
        .unwrap()
}

/// Let node `a` end, and the Run with it.
async fn finish(f: &Fixture, run_id: &str, go: &Path) {
    std::fs::write(go, "").unwrap();
    let run = wait_for(
        &f.daemon,
        run_id,
        "the Run to end",
        Duration::from_secs(90),
        |r| r["status"] == "completed" || r["status"] == "failed",
    )
    .await;
    assert_eq!(run["status"], "completed", "{run:#}");
}

#[tokio::test]
async fn provided_runner_port_mount_carries_http_several_mib_and_a_websocket() {
    let (port, _app) = start_app().await;
    let down = silent_port();
    let signals = tempfile::tempdir().unwrap();
    let go = signals.path().join("go");
    let (f, run_id) = mounted(&[("app", port), ("down", down.port)], &go, |_| {}).await;
    assert_eq!(
        f.daemon.get_json(&format!("/runs/{run_id}")).await["runner"],
        RUNNER
    );

    let root = get(&f.daemon, "app", "/").await;
    assert_eq!(root.status(), 200);
    assert!(root.text().await.unwrap().contains("href=\"/about\""));

    let host = "app.pages.localhost";
    let at = origin(&f.daemon, host);
    let client = client_for(&f.daemon, host);
    let cookie = enter(&f.daemon, "app").await;
    let body: Vec<u8> = (0..3 * 1024 * 1024).map(|i| (i % 7) as u8).collect();
    let echoed = client
        .post(format!("{at}/echo"))
        .header("cookie", &cookie)
        .body(body.clone())
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    assert!(echoed == body, "the upload crosses whole and comes back");
    let big = client
        .get(format!("{at}/big"))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    assert_eq!(big.len(), BIG_BYTES);
    assert!(big.iter().enumerate().all(|(i, b)| *b == big_byte(i)));

    let stream = tokio::net::TcpStream::connect(f.daemon.addr).await.unwrap();
    let url = format!("ws://{host}:{}/ws", f.daemon.addr.port());
    let mut request = url.into_client_request().unwrap();
    request
        .headers_mut()
        .insert("cookie", cookie.parse().unwrap());
    let (mut socket, _) = tokio_tungstenite::client_async(request, stream)
        .await
        .expect("the upgrade crosses the Runner's link");
    for word in ["hello", "again"] {
        socket.send(Message::Text(word.into())).await.unwrap();
        let answer = tokio::time::timeout(Duration::from_secs(10), socket.next())
            .await
            .expect("an answer")
            .unwrap()
            .unwrap();
        assert_eq!(
            answer.into_text().unwrap().as_str(),
            format!("echo: {word}")
        );
    }

    let refused = get(&f.daemon, "down", "/").await;
    assert_eq!(refused.status(), 502);
    let page = refused.text().await.unwrap();
    assert!(
        page.contains(&format!(
            "Nothing listens on port <code>{}</code> of Runner <code>{RUNNER_NAME}</code>",
            down.port
        )),
        "{page}"
    );

    finish(&f, &run_id, &go).await;
    // The Run ended, its mount stays: the app on the Runner may outlive it.
    assert_eq!(get(&f.daemon, "app", "/about").await.status(), 200);
}

#[tokio::test]
async fn provided_runner_port_mount_says_its_runner_is_disconnected_then_comes_back() {
    let (port, _app) = start_app().await;
    let signals = tempfile::tempdir().unwrap();
    let go = signals.path().join("go");
    let (f, run_id) = mounted(&[("cut", port)], &go, |_| {}).await;
    assert_eq!(get(&f.daemon, "cut", "/about").await.status(), 200);

    assert!(f.control.runners.cut(RUNNER, true));
    let cut = get(&f.daemon, "cut", "/about").await;
    assert_eq!(cut.status(), 502);
    let page = cut.text().await.unwrap();
    assert!(page.contains("Runner is disconnected"), "{page}");
    assert!(
        page.contains(&format!("Runner <code>{RUNNER_NAME}</code>")),
        "{page}"
    );
    // Silent since: the next reload is told at once, not after the full wait.
    let start = Instant::now();
    assert_eq!(get(&f.daemon, "cut", "/about").await.status(), 502);
    assert!(
        start.elapsed() < Duration::from_secs(3),
        "{:?}",
        start.elapsed()
    );

    assert!(f.control.runners.cut(RUNNER, false));
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let back = get(&f.daemon, "cut", "/about").await;
        if back.status() == 200 {
            assert!(back.text().await.unwrap().contains("About the app"));
            break;
        }
        assert!(Instant::now() < deadline, "never back: {}", back.status());
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    finish(&f, &run_id, &go).await;
}

#[tokio::test]
async fn provided_runner_port_mount_on_an_older_runner_says_to_update_it() {
    let (port, _app) = start_app().await;
    let signals = tempfile::tempdir().unwrap();
    let go = signals.path().join("go");
    let (f, run_id) = mounted(&[("old", port)], &go, |setup| {
        setup.says_revision = Some(6);
    })
    .await;
    let old = get(&f.daemon, "old", "/").await;
    assert_eq!(old.status(), 502);
    let page = old.text().await.unwrap();
    assert!(page.contains("Runner is too old"), "{page}");
    assert!(page.contains("update pdo there"), "{page}");
    finish(&f, &run_id, &go).await;
}
