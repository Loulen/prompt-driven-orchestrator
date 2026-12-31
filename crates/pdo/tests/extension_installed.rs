//! CORE-452 against the real daemon: an extension installed from a file runs in
//! its own process over the Canal d'extension, answers under `/ext/<id>/`, shows
//! its screen without a reload, and leaves at once when removed.
//!
//! The seam is the internal test extension, played twice: compiled into the
//! daemon (`main_with`), and installed from an executable built through the kit
//! (`examples/test_extension.rs`). What a person observes of its manifest, its
//! routes and its screen is the same, asserted on both.
//! `examples/fake_extension.rs` plays every other case with one executable.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;

use crate::cli_operator::{pdo, pdo_in};
use crate::common::TestDaemon;
use crate::test_extension::{Refusal, TestExtension};
use pdo::extension_api::{ResourceKind, Verb};

// ---- the executables ---------------------------------------------------

/// The example `name`, built by `cargo test`; built here when a runner (an
/// archive of the test binaries) did not.
pub(crate) fn example(name: &str) -> PathBuf {
    // Next to the `pdo` binary, wherever cargo lays the profile's folder out.
    let profile = Path::new(env!("CARGO_BIN_EXE_pdo")).parent().unwrap();
    let path = profile.join("examples").join(name);
    if !path.exists() {
        let status = std::process::Command::new(env!("CARGO"))
            .args(["build", "-p", "pdo-daemon", "--example", name])
            .status()
            .expect("cargo builds the example");
        assert!(status.success(), "cargo build --example {name}");
    }
    path
}

/// A folder holding the executable `extension` the daemon installs: the
/// example itself, or, with `env`, a script that sets those variables and
/// runs it.
pub(crate) fn stage(into: &Path, name: &str, example_name: &str, env: &[(&str, &str)]) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let folder = into.join(name);
    std::fs::create_dir_all(&folder).unwrap();
    let target = folder.join("extension");
    let exe = example(example_name);
    if env.is_empty() {
        std::fs::copy(exe, &target).unwrap();
    } else {
        let exports: String = env
            .iter()
            .map(|(k, v)| format!("export {k}='{v}'\n"))
            .collect();
        std::fs::write(
            &target,
            format!("#!/bin/sh\n{exports}exec '{}'\n", exe.display()),
        )
        .unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    folder
}

pub(crate) fn staging_area() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn test_extension() -> Vec<Box<dyn pdo::extension_api::Extension>> {
    TestExtension::new(Refusal::Nothing).0.boxed()
}

async fn daemon_with(extensions: Vec<Box<dyn pdo::extension_api::Extension>>) -> TestDaemon {
    TestDaemon::spawn_with_extensions(|_| Ok(()), extensions)
        .await
        .unwrap()
}

// ---- HTTP helpers --------------------------------------------------------

pub(crate) async fn install(daemon: &TestDaemon, folder: &Path) -> (u16, Value) {
    let response = reqwest::Client::new()
        .post(format!("{}/installed-extensions", daemon.url()))
        .json(&json!({ "path": folder }))
        .send()
        .await
        .unwrap();
    let status = response.status().as_u16();
    (status, response.json().await.unwrap_or(Value::Null))
}

pub(crate) async fn remove(daemon: &TestDaemon, id: &str) -> u16 {
    reqwest::Client::new()
        .delete(format!(
            "{}/installed-extensions/{id}?confirmed=true",
            daemon.url()
        ))
        .send()
        .await
        .unwrap()
        .status()
        .as_u16()
}

pub(crate) async fn get(daemon: &TestDaemon, path: &str) -> (u16, String) {
    let response = reqwest::get(format!("{}{path}", daemon.url()))
        .await
        .unwrap();
    (response.status().as_u16(), response.text().await.unwrap())
}

pub(crate) fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

pub(crate) async fn extensions(daemon: &TestDaemon) -> Value {
    daemon.get_json("/installed-extensions").await
}

pub(crate) fn alive(pid: u64) -> bool {
    std::path::Path::new(&format!("/proc/{pid}")).exists()
        && std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .map(|stat| !stat.contains(") Z "))
            .unwrap_or(false)
}

pub(crate) async fn eventually<F: FnMut() -> bool>(what: &str, mut check: F) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !check() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Wait until the first extension of the list is in `state`.
pub(crate) async fn eventually_in_state(daemon: &TestDaemon, state: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while extensions(daemon).await[0]["state"] != state {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for the state {state}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

// ---- the same assertions, compiled and installed ----------------------------

/// What a person observes of the test extension: its entry in the index the
/// interface reads (its screen), its Ressources, its routes.
async fn observe(daemon: &TestDaemon) -> Value {
    let index = daemon.get_json("/ext").await;
    let entry = index
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == "test")
        .expect("the test extension is in the index")
        .clone();
    let catalogue = daemon.get_json("/resources").await;
    let note = catalogue
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["resource"] == "test/note")
        .cloned();
    let (status, root) = get(daemon, "/ext/test").await;
    let root = json(&root);
    assert_eq!(status, 200);
    assert!(
        root["data_dir"]
            .as_str()
            .unwrap()
            .ends_with(".pdo/extensions/test"),
        "{root}"
    );
    let (bundle_status, bundle) = get(daemon, "/ext/test/ui.js").await;
    let (icon_status, icon) = get(daemon, "/ext/test/icon.svg").await;
    let (missing_status, missing) = get(daemon, "/ext/test/no-such-route").await;
    let refusal = reqwest::Client::new()
        .post(format!("{}/ext/test/refusal", daemon.url()))
        .json(&json!({ "refuse": "none" }))
        .send()
        .await
        .unwrap();
    let refusal_status = refusal.status().as_u16();
    let refusal = refusal.text().await.unwrap();
    json!({
        "entry": entry,
        "note": note,
        "root_id": root["id"],
        "bundle": [bundle_status, bundle],
        "icon": [icon_status, icon],
        "missing": [missing_status, json(&missing)],
        "refusal": [refusal_status, json(&refusal)],
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn the_test_extension_shows_the_same_manifest_routes_and_screen_compiled_and_installed() {
    let compiled = daemon_with(test_extension()).await;
    let compiled_view = observe(&compiled).await;
    assert_eq!(
        compiled_view["entry"]["ui"]["bundle_url"],
        "/ext/test/ui.js"
    );

    let installed = daemon_with(vec![]).await;
    let area = staging_area();
    let folder = stage(area.path(), "test", "test_extension", &[]);
    let (status, view) = install(&installed, &folder).await;
    assert_eq!(status, 201, "{view}");
    let installed_view = observe(&installed).await;

    assert_eq!(installed_view, compiled_view);
}

// ---- the lifecycle -------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn an_extension_installed_from_a_file_runs_in_its_own_process_and_leaves_with_its_removal() {
    let daemon = daemon_with(vec![]).await;
    assert_eq!(
        extensions(&daemon).await,
        json!([]),
        "no extension at first"
    );
    let mut ws = daemon.connect_ws().await.unwrap();
    let area = staging_area();
    let folder = stage(area.path(), "test", "test_extension", &[]);

    let (status, view) = install(&daemon, &folder).await;

    assert_eq!(status, 201, "{view}");
    assert_eq!(view["id"], "test");
    assert_eq!(view["kind"], "installed");
    assert_eq!(view["state"], "running");
    assert_eq!(view["source"], "From a file");
    let pid = view["pid"].as_u64().expect("its own process");
    assert!(alive(pid));
    assert_ne!(pid, u64::from(std::process::id()));
    // The list the screen reads says the same.
    let list = extensions(&daemon).await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["version"], "0.0.0");
    // The UI learns it from an event, and its screen is in the index.
    wait_for_event(&mut ws, "extensions_changed").await;
    let index = daemon.get_json("/ext").await;
    assert_eq!(index[0]["id"], "test");
    assert_eq!(index[0]["ui"]["bundle_url"], "/ext/test/ui.js");
    // Its own routes answer.
    assert_eq!(json(&get(&daemon, "/ext/test").await.1)["id"], "test");
    // It listens on no TCP port.
    assert!(
        listens_on_no_tcp_port(pid),
        "pid {pid} listens on a TCP port"
    );
    // Its data folder is the one a compiled extension has.
    assert!(daemon.home().join(".pdo/extensions/test").is_dir());

    assert_eq!(remove(&daemon, "test").await, 204);

    wait_for_event(&mut ws, "extensions_changed").await;
    assert_eq!(
        daemon.get_json("/ext").await,
        json!([]),
        "its screen is gone"
    );
    let (status, body) = get(&daemon, "/ext/test").await;
    assert_eq!(status, 404);
    assert_eq!(json(&body)["error"], "extension_not_found");
    assert_eq!(extensions(&daemon).await, json!([]));
    eventually("its process to stop", || !alive(pid)).await;
    assert!(
        daemon.home().join(".pdo/extensions/test").is_dir(),
        "its data is kept"
    );
    assert!(!daemon.home().join(".pdo/extension-bin/test").exists());
}

async fn wait_for_event(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    kind: &str,
) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let message = tokio::time::timeout(remaining, ws.next())
            .await
            .unwrap_or_else(|_| panic!("no `{kind}` event on /ws"))
            .expect("ws closed")
            .expect("ws error");
        if let Message::Text(text) = message {
            if json(text.as_str())["type"] == kind {
                return;
            }
        }
    }
}

/// Whether process `pid` holds no listening TCP socket (`/proc/net/tcp*`
/// lists the sockets of the whole machine: match by inode).
fn listens_on_no_tcp_port(pid: u64) -> bool {
    let mut inodes = std::collections::HashSet::new();
    for entry in std::fs::read_dir(format!("/proc/{pid}/fd"))
        .unwrap()
        .flatten()
    {
        if let Ok(target) = std::fs::read_link(entry.path()) {
            let target = target.to_string_lossy().into_owned();
            if let Some(inode) = target
                .strip_prefix("socket:[")
                .and_then(|t| t.strip_suffix(']'))
            {
                inodes.insert(inode.to_string());
            }
        }
    }
    for table in ["/proc/net/tcp", "/proc/net/tcp6"] {
        let Ok(text) = std::fs::read_to_string(table) else {
            continue;
        };
        for line in text.lines().skip(1) {
            let columns: Vec<&str> = line.split_whitespace().collect();
            // State `0A` is LISTEN; the inode is the tenth column.
            if columns.get(3) == Some(&"0A") && columns.get(9).is_some_and(|i| inodes.contains(*i))
            {
                return false;
            }
        }
    }
    true
}

// ---- refusals ---------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn an_actor_who_may_not_install_is_told_so_and_nothing_runs() {
    let refusing = TestExtension::new(Refusal::Only(
        ResourceKind::InstalledExtension,
        Verb::Create,
    ))
    .0
    .boxed();
    let daemon = daemon_with(refusing).await;
    let area = staging_area();
    let folder = stage(area.path(), "fake", "fake_extension", &[]);

    let (status, body) = install(&daemon, &folder).await;

    assert_eq!(status, 403, "{body}");
    assert_eq!(body["error"], "operation_refused");
    let listed = extensions(&daemon).await;
    assert!(
        listed
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["kind"] == "compiled"),
        "{listed}"
    );
    let out = pdo(
        &daemon,
        &["ext", "install", "--file", folder.to_str().unwrap()],
    )
    .await;
    assert_eq!(out.code, Some(1), "{}", out.stderr);
    assert!(
        out.stderr.contains("Ask an administrator"),
        "{}",
        out.stderr
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_executable_that_cannot_be_an_extension_is_refused_with_its_reason_and_nothing_stays() {
    let compiled = daemon_with(test_extension()).await;
    let area = staging_area();
    let nothing = area.path().join("empty");
    std::fs::create_dir_all(&nothing).unwrap();
    let dies = stage(
        area.path(),
        "dies",
        "fake_extension",
        &[("FAKE_CONTRACT", "0.4")],
    );
    // A script that exits before it answers.
    let exits = area.path().join("exits");
    std::fs::create_dir_all(&exits).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(exits.join("extension"), "#!/bin/sh\nexit 3\n").unwrap();
        std::fs::set_permissions(
            exits.join("extension"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
    }
    let cases: Vec<(PathBuf, u16, &str, &str)> = vec![
        (
            area.path().join("absent"),
            404,
            "file_not_found",
            "does not exist",
        ),
        (nothing, 422, "no_executable", "extension"),
        (exits, 422, "handshake_failed", "exited"),
        (dies, 422, "invalid_extension", "0.4"),
        (
            stage(
                area.path(),
                "bad-id",
                "fake_extension",
                &[("FAKE_ID", "Bad_Id")],
            ),
            422,
            "invalid_extension",
            "Bad_Id",
        ),
        (
            stage(
                area.path(),
                "reserved",
                "fake_extension",
                &[("FAKE_ID", "list")],
            ),
            422,
            "reserved_id",
            "pdo ext list",
        ),
        (
            stage(
                area.path(),
                "taken",
                "fake_extension",
                &[("FAKE_ID", "test")],
            ),
            409,
            "id_taken",
            "compiled",
        ),
    ];
    for (path, status, error, mention) in cases {
        let (got, body) = install(&compiled, &path).await;
        assert_eq!(got, status, "{path:?}: {body}");
        assert_eq!(body["error"], error, "{path:?}: {body}");
        assert!(
            body["message"].as_str().unwrap().contains(mention),
            "{path:?}: {body}"
        );
    }
    // Nothing stayed registered: only the compiled extension is there.
    let listed = extensions(&compiled).await;
    assert_eq!(listed.as_array().unwrap().len(), 1, "{listed}");
    assert_eq!(listed[0]["kind"], "compiled");
    assert_eq!(compiled.get_json("/ext").await.as_array().unwrap().len(), 1);
    // The compiled extension answers as before, and no executable is kept.
    assert_eq!(json(&get(&compiled, "/ext/test").await.1)["id"], "test");
    assert!(!compiled.home().join(".pdo/extension-bin/fake").exists());
    // Nothing of the refused ones is running.
    let area_text = area.path().display().to_string();
    let still_running = std::fs::read_dir("/proc")
        .unwrap()
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .chars()
                .all(|c| c.is_ascii_digit())
        })
        .filter_map(|e| std::fs::read_link(e.path().join("exe")).ok())
        .filter(|exe| exe.display().to_string().contains(&area_text))
        .count();
    assert_eq!(still_running, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_id_already_installed_is_refused_too() {
    let daemon = daemon_with(vec![]).await;
    let area = staging_area();
    let first = stage(area.path(), "one", "fake_extension", &[]);
    let second = stage(
        area.path(),
        "two",
        "fake_extension",
        &[("FAKE_VERSION", "0.2.0")],
    );
    assert_eq!(install(&daemon, &first).await.0, 201);

    let (status, body) = install(&daemon, &second).await;

    assert_eq!((status, body["error"].as_str()), (409, Some("id_taken")));
    assert!(body["message"].as_str().unwrap().contains("installed"));
    assert_eq!(extensions(&daemon).await[0]["version"], "0.1.0");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_compiled_extension_cannot_be_removed_or_restarted() {
    let daemon = daemon_with(test_extension()).await;
    assert_eq!(remove(&daemon, "test").await, 409);
    assert_eq!(remove(&daemon, "nobody").await, 404);
    let restart = reqwest::Client::new()
        .post(format!(
            "{}/installed-extensions/test/restart",
            daemon.url()
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(restart.status().as_u16(), 409);
    let listed = extensions(&daemon).await;
    assert_eq!(listed[0]["kind"], "compiled");
    assert_eq!(listed[0]["state"], "running");
    assert_eq!(listed[0]["source"], "PDO");
    assert_eq!(json(&get(&daemon, "/ext/test").await.1)["id"], "test");
}

// ---- the relay -------------------------------------------------------------

async fn daemon_with_fake(
    extensions: Vec<Box<dyn pdo::extension_api::Extension>>,
) -> (TestDaemon, tempfile::TempDir) {
    let daemon = daemon_with(extensions).await;
    let area = staging_area();
    let folder = stage(area.path(), "fake", "fake_extension", &[]);
    let (status, body) = install(&daemon, &folder).await;
    assert_eq!(status, 201, "{body}");
    (daemon, area)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_reaches_the_extensions_router_with_its_headers_and_the_identity_the_daemon_resolved(
) {
    // The compiled test extension identifies `x-pdo-test-actor: alice`.
    let (daemon, _area) = daemon_with_fake(test_extension()).await;
    let client = reqwest::Client::new();

    let identified = client
        .get(format!("{}/ext/fake/whoami", daemon.url()))
        .header("x-pdo-test-actor", "alice")
        .send()
        .await
        .unwrap();
    assert_eq!(
        identified.json::<Value>().await.unwrap(),
        json!({ "kind": "identified", "namespace": "test", "id": "alice" })
    );
    // A caller cannot name its own Actor: the header of the channel is the daemon's.
    let spoofed = client
        .get(format!("{}/ext/fake/whoami", daemon.url()))
        .header(
            "x-pdo-actor",
            r#"{"kind":"agent","run_id":"r","node_id":"n"}"#,
        )
        .header("x-pdo-extension-secret", "guess")
        .send()
        .await
        .unwrap();
    assert_eq!(
        spoofed.json::<Value>().await.unwrap(),
        json!({ "kind": "local_operator" })
    );

    // Headers and the query reach the router unchanged; the URI is as received.
    let headers = client
        .post(format!("{}/ext/fake/headers?x=1&y=two", daemon.url()))
        .header("x-custom", "kept")
        .header("accept-language", "fr")
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(headers["x-custom"], "kept");
    assert_eq!(headers["accept-language"], "fr");
    assert!(headers.get("x-pdo-extension-secret").is_none(), "{headers}");
    let uri = client
        .get(format!("{}/ext/fake/uri?x=1&y=two", daemon.url()))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(uri["original"], "/ext/fake/uri?x=1&y=two");
    assert_eq!(uri["seen"], "/uri?x=1&y=two");
    // A path it does not serve answers as a compiled extension does.
    let (status, body) = get(&daemon, "/ext/fake/nope").await;
    assert_eq!(status, 404);
    assert_eq!(json(&body)["error"], "not_found");
    assert_eq!(json(&body)["id"], "fake");
}

#[tokio::test(flavor = "multi_thread")]
async fn bodies_are_streamed_both_ways_and_a_websocket_upgrades() {
    let (daemon, _area) = daemon_with_fake(vec![]).await;
    let client = reqwest::Client::new();

    // A big body comes back whole.
    let body: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
    let echoed = client
        .post(format!("{}/ext/fake/echo", daemon.url()))
        .body(body.clone())
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    assert_eq!(echoed.len(), body.len());
    assert!(echoed[..] == body[..]);

    // A response is relayed as it is written, not once it is complete.
    let started = Instant::now();
    let mut response = client
        .get(format!("{}/ext/fake/stream", daemon.url()))
        .send()
        .await
        .unwrap();
    let first = response.chunk().await.unwrap().unwrap();
    let first_after = started.elapsed();
    assert_eq!(&first[..], b"one ");
    let mut rest = Vec::new();
    while let Some(chunk) = response.chunk().await.unwrap() {
        rest.extend_from_slice(&chunk);
    }
    assert_eq!(rest, b"two three");
    assert!(first_after < Duration::from_millis(300), "{first_after:?}");
    assert!(
        started.elapsed() >= Duration::from_millis(350),
        "{:?}",
        started.elapsed()
    );

    // A WebSocket upgrade is tunnelled.
    let url = format!("ws://{}/ext/fake/ws", daemon.addr);
    let (mut socket, response) = tokio_tungstenite::connect_async(url).await.unwrap();
    assert_eq!(response.status().as_u16(), 101);
    socket.send(Message::Text("bonjour".into())).await.unwrap();
    let answer = socket.next().await.unwrap().unwrap();
    assert_eq!(answer, Message::Text("echo: bonjour".into()));
}

// ---- boot, crash, restart ----------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn extensions_installed_by_a_previous_run_start_again_with_the_daemon() {
    let instance = tempfile::tempdir().unwrap();
    let home = instance.path().join("home");
    let repo = instance.path().join("repo");
    let area = staging_area();
    let folder = stage(area.path(), "test", "test_extension", &[]);
    let first_pid;
    {
        let first = TestDaemon::spawn_at_in_home(&repo, &home, vec![])
            .await
            .unwrap();
        let (status, view) = install(&first, &folder).await;
        assert_eq!(status, 201, "{view}");
        first_pid = view["pid"].as_u64().unwrap();
    }

    // A second daemon over the same instance, without the source folder.
    std::fs::remove_dir_all(&folder).unwrap();
    let second = TestDaemon::spawn_at_in_home(&repo, &home, vec![])
        .await
        .unwrap();

    eventually_in_state(&second, "running").await;
    let list = extensions(&second).await;
    assert_ne!(list[0]["pid"].as_u64().unwrap(), first_pid, "a new process");
    assert_eq!(json(&get(&second, "/ext/test").await.1)["id"], "test");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_extension_that_dies_is_restarted_with_its_reason_and_its_routes_say_so() {
    let daemon = daemon_with(vec![]).await;
    let area = staging_area();
    let folder = stage(
        area.path(),
        "fake",
        "fake_extension",
        &[("FAKE_EXIT_MS", "300")],
    );
    assert_eq!(install(&daemon, &folder).await.0, 201);

    eventually_in_state(&daemon, "restarting").await;

    let list = extensions(&daemon).await;
    assert!(
        list[0]["detail"].as_str().unwrap().contains("exited"),
        "{list}"
    );
    assert_eq!(list[0]["restart"]["attempt"], 1, "{list}");
    assert_eq!(list[0]["restart"]["max"], 5, "{list}");
    let (status, body) = get(&daemon, "/ext/fake/whoami").await;
    assert_eq!(status, 502);
    assert_eq!(json(&body)["error"], "extension_unavailable");
    // The daemon is fine, and the extension can still be removed, while it
    // waits to start again.
    assert_eq!(get(&daemon, "/runs").await.0, 200);
    assert_eq!(remove(&daemon, "fake").await, 204);
    assert_eq!(extensions(&daemon).await, json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restarted_extension_runs_in_a_new_process_on_the_same_data() {
    let (daemon, _area) = daemon_with_fake(vec![]).await;
    let before = extensions(&daemon).await[0]["pid"].as_u64().unwrap();

    let response = reqwest::Client::new()
        .post(format!(
            "{}/installed-extensions/fake/restart",
            daemon.url()
        ))
        .send()
        .await
        .unwrap();

    assert_eq!(response.status().as_u16(), 200);
    let view: Value = response.json().await.unwrap();
    assert_eq!(view["state"], "running");
    assert_ne!(view["pid"].as_u64().unwrap(), before);
    eventually("the old process to stop", || !alive(before)).await;
    assert_eq!(get(&daemon, "/ext/fake/whoami").await.0, 200);
}

// ---- the CLI ---------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn the_cli_installs_lists_and_removes_with_json_output() {
    let daemon = daemon_with(test_extension()).await;
    let area = staging_area();
    let folder = stage(area.path(), "fake", "fake_extension", &[]);
    let cwd = area.path().to_path_buf();
    let url = daemon.url();

    let installed = pdo_in(
        &url,
        &cwd,
        &[
            "ext",
            "install",
            "--file",
            folder.to_str().unwrap(),
            "--json",
        ],
    )
    .await;
    let view = installed.json();
    assert_eq!(
        (view["id"].as_str(), view["state"].as_str()),
        (Some("fake"), Some("running"))
    );

    let listed = pdo_in(&url, &cwd, &["ext", "list", "--json"]).await.json();
    let kinds: Vec<(&str, &str)> = listed
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (e["id"].as_str().unwrap(), e["kind"].as_str().unwrap()))
        .collect();
    assert!(
        kinds.contains(&("test", "compiled")) && kinds.contains(&("fake", "installed")),
        "{kinds:?}"
    );
    let table = pdo_in(&url, &cwd, &["ext", "list"]).await;
    assert!(
        table
            .ok()
            .contains("fake\tinstalled\t0.1.0\trunning\tFrom a file"),
        "{}",
        table.stdout
    );

    // A relative path works too: the CLI makes it absolute for the daemon.
    let again = pdo_in(&url, area.path(), &["ext", "install", "--file", "fake"]).await;
    assert_eq!(again.code, Some(1));
    assert!(again.stderr.contains("already"), "{}", again.stderr);

    let removed = pdo_in(&url, &cwd, &["ext", "remove", "fake", "--json"])
        .await
        .json();
    assert_eq!(removed, json!({ "id": "fake", "removed": true }));
    let gone = pdo_in(&url, &cwd, &["ext", "remove", "fake"]).await;
    assert_eq!(gone.code, Some(1));
    assert!(
        gone.stderr.contains("no extension `fake`"),
        "{}",
        gone.stderr
    );
}

// ---- the process's life is the daemon's -------------------------------------

/// A free loopback port: bound, read, released.
pub(crate) fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// A real `pdo daemon` over `home`, with `env` added to its environment;
/// its child and its URL.
pub(crate) async fn real_daemon(
    home: &Path,
    env: &[(&str, &str)],
) -> (std::process::Child, String) {
    real_daemon_on(free_port(), home, env).await
}

/// [`real_daemon`] on `port`: a daemon started again finds the tmux sessions
/// of the former one, whose socket is the port's.
pub(crate) async fn real_daemon_on(
    port: u16,
    home: &Path,
    env: &[(&str, &str)],
) -> (std::process::Child, String) {
    let child = std::process::Command::new(env!("CARGO_BIN_EXE_pdo"))
        .current_dir(home)
        .args(["daemon", "--port", &port.to_string()])
        .env("HOME", home)
        .env("PDO_BIND", "127.0.0.1")
        .env("PDO_PRICE_SYNC", "off")
        .env("PDO_UPDATE_CHECK", "0")
        .env("PDO_DAEMON_NO_CLEANUP", "1")
        .envs(env.iter().copied())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn pdo daemon");
    let url = format!("http://127.0.0.1:{port}");
    let deadline = Instant::now() + Duration::from_secs(60);
    while reqwest::get(format!("{url}/sessions")).await.is_err() {
        assert!(Instant::now() < deadline, "the daemon did not come up");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    (child, url)
}

/// A real `pdo daemon` over a fresh home, with one extension installed from
/// `folder`; its child and the extension's process id.
async fn real_daemon_with_extension(home: &Path, folder: &Path) -> (std::process::Child, u64) {
    let (child, url) = real_daemon(home, &[]).await;
    let installed = pdo_in(
        &url,
        home,
        &[
            "ext",
            "install",
            "--file",
            folder.to_str().unwrap(),
            "--json",
        ],
    )
    .await
    .json();
    (child, installed["pid"].as_u64().expect("a running process"))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_killed_outright_takes_its_extensions_processes_with_it() {
    let area = staging_area();
    let folder = stage(area.path(), "test", "test_extension", &[]);
    let home = tempfile::tempdir().unwrap();
    let (mut daemon, pid) = real_daemon_with_extension(home.path(), &folder).await;
    assert!(alive(pid));

    // SIGKILL: the daemon runs nothing on its way out. The extension sees its
    // standard input end, which the daemon alone held open.
    daemon.kill().unwrap();
    let _ = daemon.wait();

    eventually("the extension's process to leave with its daemon", || {
        !alive(pid)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_asked_to_stop_stops_its_extensions_processes() {
    let area = staging_area();
    let folder = stage(area.path(), "test", "test_extension", &[]);
    let home = tempfile::tempdir().unwrap();
    let (mut daemon, pid) = real_daemon_with_extension(home.path(), &folder).await;
    assert!(alive(pid));

    // SAFETY: a signal to the child this test spawned.
    unsafe { libc::kill(daemon.id() as i32, libc::SIGTERM) };
    let _ = daemon.wait();

    eventually("the extension's process to stop with its daemon", || {
        !alive(pid)
    })
    .await;
}
