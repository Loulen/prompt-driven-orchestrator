//! CORE-456 against the real daemon and a fake Source: no network, a GitHub
//! look-alike on localhost serves the Releases and their assets.
//!
//! The extensions a Release publishes are the test executable
//! (`examples/fake_extension.rs`) behind a one-line script that sets what it
//! declares, so every case (a mismatching handshake, a corrupt download) is a
//! Release the fake builds.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::cli_operator::pdo_in;
use crate::common::TestDaemon;
use crate::extension_installed::{example, extensions, get as http_get};
use crate::test_extension::{Refusal, TestExtension};
use pdo::extension_api::{ResourceKind, Verb, CONTRACT_VERSION};

const TARGETS: [&str; 4] = [
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
];

// ---- the fake Source ---------------------------------------------------------

#[derive(Default)]
pub(crate) struct Repo {
    /// The token a private repository wants.
    pub(crate) token: Option<String>,
    /// `Some(status)`: every call answers that status.
    pub(crate) broken: Option<u16>,
    /// Newest first.
    pub(crate) releases: Vec<Release>,
    files: BTreeMap<String, String>,
    readme: Option<String>,
}

pub(crate) struct Release {
    tag: String,
    assets: Vec<(String, Vec<u8>)>,
}

#[derive(Default)]
struct World {
    repos: BTreeMap<String, Repo>,
}

type Shared = Arc<Mutex<World>>;

pub(crate) struct FakeSource {
    pub(crate) base: String,
    world: Shared,
}

impl FakeSource {
    pub(crate) async fn start() -> Self {
        let world: Shared = Shared::default();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let router = Router::new()
            .route("/repos/{owner}/{name}/releases", get(releases))
            .route("/repos/{owner}/{name}/contents/{*path}", get(contents))
            .route("/repos/{owner}/{name}/readme", get(readme))
            .route("/dl/{owner}/{name}/{tag}/{asset}", get(download_public))
            .route("/assets/{owner}/{name}/{tag}/{asset}", get(download_api))
            .with_state((base.clone(), world.clone()));
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        Self { base, world }
    }

    pub(crate) fn repo(&self, name: &str, build: impl FnOnce(&mut Repo)) {
        let mut world = self.world.lock().unwrap();
        build(world.repos.entry(name.to_string()).or_default());
    }
}

type Ctx = State<(String, Shared)>;

/// `Err` with the answer a call to `repo` gets before anything else: broken,
/// or a missing / wrong token.
fn gate(world: &Shared, repo: &str, headers: &HeaderMap) -> Result<(), Box<Response>> {
    let world = world.lock().unwrap();
    let Some(found) = world.repos.get(repo) else {
        return Err(Box::new(StatusCode::NOT_FOUND.into_response()));
    };
    if let Some(status) = found.broken {
        return Err(Box::new(
            StatusCode::from_u16(status).unwrap().into_response(),
        ));
    }
    if let Some(token) = &found.token {
        let given = headers.get("authorization").and_then(|v| v.to_str().ok());
        if given != Some(&format!("Bearer {token}")) {
            return Err(Box::new(StatusCode::UNAUTHORIZED.into_response()));
        }
    }
    Ok(())
}

async fn releases(
    State((base, world)): Ctx,
    Path((owner, name)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let repo = format!("{owner}/{name}");
    if let Err(answer) = gate(&world, &repo, &headers) {
        return *answer;
    }
    let world = world.lock().unwrap();
    let list: Vec<Value> = world.repos[&repo]
        .releases
        .iter()
        .map(|r| {
            let assets: Vec<Value> = r
                .assets
                .iter()
                .enumerate()
                .map(|(i, (asset, bytes))| {
                    json!({
                        "id": i, "name": asset, "size": bytes.len(),
                        "url": format!("{base}/assets/{repo}/{}/{asset}", r.tag),
                        "browser_download_url": format!("{base}/dl/{repo}/{}/{asset}", r.tag),
                    })
                })
                .collect();
            json!({"tag_name": r.tag, "draft": false, "prerelease": false,
                   "published_at": "2026-12-05T10:00:00Z", "assets": assets})
        })
        .collect();
    Json(list).into_response()
}

fn bytes_of(world: &Shared, repo: &str, tag: &str, asset: &str) -> Option<Vec<u8>> {
    let world = world.lock().unwrap();
    let release = world
        .repos
        .get(repo)?
        .releases
        .iter()
        .find(|r| r.tag == tag)?;
    release
        .assets
        .iter()
        .find(|(name, _)| name == asset)
        .map(|(_, bytes)| bytes.clone())
}

async fn download_public(
    State((_, world)): Ctx,
    Path((owner, name, tag, asset)): Path<(String, String, String, String)>,
) -> Response {
    let repo = format!("{owner}/{name}");
    if world
        .lock()
        .unwrap()
        .repos
        .get(&repo)
        .and_then(|r| r.token.as_ref())
        .is_some()
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    match bytes_of(&world, &repo, &tag, &asset) {
        Some(bytes) => bytes.into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn download_api(
    State((_, world)): Ctx,
    Path((owner, name, tag, asset)): Path<(String, String, String, String)>,
    headers: HeaderMap,
) -> Response {
    let repo = format!("{owner}/{name}");
    if let Err(answer) = gate(&world, &repo, &headers) {
        return *answer;
    }
    match bytes_of(&world, &repo, &tag, &asset) {
        Some(bytes) => bytes.into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn contents(
    State((_, world)): Ctx,
    Path((owner, name, path)): Path<(String, String, String)>,
    headers: HeaderMap,
) -> Response {
    let repo = format!("{owner}/{name}");
    if let Err(answer) = gate(&world, &repo, &headers) {
        return *answer;
    }
    match world.lock().unwrap().repos[&repo].files.get(&path) {
        Some(text) => text.clone().into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn readme(
    State((_, world)): Ctx,
    Path((owner, name)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let repo = format!("{owner}/{name}");
    if let Err(answer) = gate(&world, &repo, &headers) {
        return *answer;
    }
    match &world.lock().unwrap().repos[&repo].readme {
        Some(text) => text.clone().into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

// ---- the Releases the fake publishes --------------------------------------------

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// What an extension release is made of; `Default` is a good one.
pub(crate) struct Publish<'a> {
    pub(crate) id: &'a str,
    pub(crate) version: &'a str,
    pub(crate) contract: String,
    /// The hooks the manifest announces; the executable declares `on_event`.
    pub(crate) hooks: Vec<&'a str>,
    pub(crate) capabilities: Vec<&'a str>,
    pub(crate) targets: Vec<&'a str>,
    /// The version the executable declares, when it is not the published one.
    pub(crate) declares_version: Option<&'a str>,
    /// Bytes served in place of the executable the digest was computed on.
    pub(crate) corrupt: Option<Vec<u8>>,
    /// The hooks the executable declares, when they are not `on_event`.
    pub(crate) declares_hooks: Option<Vec<&'a str>>,
    /// The executable exits as it is told to start.
    pub(crate) exits_at_start: bool,
}

impl<'a> Publish<'a> {
    pub(crate) fn new(id: &'a str, version: &'a str) -> Self {
        Self {
            id,
            version,
            contract: CONTRACT_VERSION.to_string(),
            hooks: vec!["on_event"],
            capabilities: vec!["add screens", "serve routes"],
            targets: TARGETS.to_vec(),
            declares_version: None,
            corrupt: None,
            declares_hooks: None,
            exits_at_start: false,
        }
    }

    /// The assets of one Release carrying this extension.
    fn assets(&self) -> Vec<(String, Vec<u8>)> {
        let id = self.id;
        let script = format!(
            "#!/bin/sh\nexport FAKE_ID='{id}' FAKE_NAME='{id}' FAKE_VERSION='{}' FAKE_HOOKS='{}'{}\nexec '{}'\n",
            self.declares_version.unwrap_or(self.version),
            self.declares_hooks
                .clone()
                .unwrap_or_else(|| vec!["on_event"])
                .join(","),
            if self.exits_at_start {
                " FAKE_EXIT_AT_START=1"
            } else {
                ""
            },
            example("fake_extension").display()
        )
        .into_bytes();
        let ui = format!("// ui of {id}").into_bytes();
        let executables: Value = self
            .targets
            .iter()
            .map(|t| {
                (
                    t.to_string(),
                    json!({"asset": format!("{id}-{t}"), "sha256": sha256(&script)}),
                )
            })
            .collect::<serde_json::Map<_, _>>()
            .into();
        let manifest = json!({
            "format": 1, "id": id, "name": id, "version": self.version,
            "description": format!("{id} does one thing."),
            "contract": self.contract, "capabilities": self.capabilities,
            "hooks": self.hooks, "readme": format!("extensions/{id}/README.md"),
            "ui": {"asset": format!("{id}-ui.js"), "sha256": sha256(&ui)},
            "executables": executables,
        });
        let served = self.corrupt.clone().unwrap_or(script);
        let mut assets = vec![
            (
                format!("{id}.manifest.json"),
                serde_json::to_vec(&manifest).unwrap(),
            ),
            (format!("{id}-ui.js"), ui),
        ];
        for t in &self.targets {
            assets.push((format!("{id}-{t}"), served.clone()));
        }
        assets
    }
}

pub(crate) fn release(tag: &str, publishes: &[Publish]) -> Release {
    Release {
        tag: tag.into(),
        assets: publishes.iter().flat_map(Publish::assets).collect(),
    }
}

// ---- the daemon -------------------------------------------------------------------

static ENV: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub(crate) async fn daemon_reading(source: &FakeSource, refusal: Refusal) -> TestDaemon {
    let _env = ENV.lock().await;
    std::env::set_var("PDO_EXTENSION_SOURCE_API", &source.base);
    let daemon =
        TestDaemon::spawn_with_extensions(|_| Ok(()), TestExtension::new(refusal).0.boxed())
            .await
            .unwrap();
    std::env::remove_var("PDO_EXTENSION_SOURCE_API");
    daemon
}

pub(crate) async fn send(
    daemon: &TestDaemon,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> (u16, Value) {
    let client = reqwest::Client::new();
    let url = format!("{}{path}", daemon.url());
    let request = match method {
        "POST" => client.post(url),
        "PUT" => client.put(url),
        "DELETE" => client.delete(url),
        _ => client.get(url),
    };
    let request = match body {
        Some(body) => request.json(&body),
        None => request,
    };
    let response = request.send().await.unwrap();
    let status = response.status().as_u16();
    (status, response.json().await.unwrap_or(Value::Null))
}

pub(crate) async fn add_source(daemon: &TestDaemon, repo: &str) -> (u16, Value) {
    send(
        daemon,
        "POST",
        "/extension-sources",
        Some(json!({"repo": repo})),
    )
    .await
}

pub(crate) fn listing<'a>(market: &'a Value, id: &str) -> &'a Value {
    market["extensions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no `{id}` in {market}"))
}

fn versions(listing: &Value) -> Vec<&str> {
    listing["versions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["version"].as_str().unwrap())
        .collect()
}

pub(crate) fn installed_ids(listed: &Value) -> Vec<String> {
    listed
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "installed")
        .map(|e| e["id"].as_str().unwrap().to_string())
        .collect()
}

pub(crate) fn install_body(source: &str, id: &str, version: &str, confirmed: bool) -> Value {
    json!({"source": source, "id": id, "version": version, "confirmed": confirmed})
}

// ---- reading a Source ------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn a_public_source_lists_its_extensions_with_their_versions() {
    let source = FakeSource::start().await;
    source.repo("acme/tools", |r| {
        r.releases = vec![
            release("v0.2.0", &[Publish::new("demo", "0.2.0")]),
            release("v0.1.0", &[Publish::new("demo", "0.1.0")]),
        ];
    });
    let daemon = daemon_reading(&source, Refusal::Nothing).await;

    let (status, view) = add_source(&daemon, "https://github.com/acme/tools.git").await;

    assert_eq!(status, 201, "{view}");
    assert_eq!(view["repo"], "acme/tools");
    assert_eq!(view["access"], "public");
    assert_eq!(view["extension_count"], 1);
    assert!(view["error"].is_null(), "{view}");
    let (_, market) = send(&daemon, "GET", "/marketplace", None).await;
    let demo = listing(&market, "demo");
    assert_eq!(versions(demo), ["0.2.0", "0.1.0"]);
    assert!(demo["versions"]
        .as_array()
        .unwrap()
        .iter()
        .all(|v| v["compatible"] == true));
    assert_eq!(demo["source"], "acme/tools");
    assert_eq!(
        demo["versions"][0]["capabilities"],
        json!(["add screens", "serve routes"])
    );
    let (again, body) = add_source(&daemon, "acme/tools").await;
    assert_eq!(
        (again, body["error"].as_str()),
        (409, Some("source_already_added"))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_repository_may_publish_several_extensions_each_with_its_own_readme() {
    let source = FakeSource::start().await;
    source.repo("acme/suite", |r| {
        r.releases = vec![release(
            "v1",
            &[
                Publish::new("demo", "1.0.0"),
                Publish::new("extras", "2.3.0"),
            ],
        )];
        r.files
            .insert("extensions/demo/README.md".into(), "# Demo".into());
        r.readme = Some("# The suite".into());
    });
    let daemon = daemon_reading(&source, Refusal::Nothing).await;
    add_source(&daemon, "acme/suite").await;

    let (_, market) = send(&daemon, "GET", "/marketplace", None).await;

    assert_eq!(versions(listing(&market, "demo")), ["1.0.0"]);
    assert_eq!(versions(listing(&market, "extras")), ["2.3.0"]);
    assert_eq!(
        listing(&market, "demo")["siblings"],
        json!([{"id": "extras", "name": "extras"}])
    );
    let (_, own) = send(
        &daemon,
        "GET",
        "/marketplace/readme?source=acme/suite&id=demo",
        None,
    )
    .await;
    assert_eq!(
        (
            own["markdown"].as_str(),
            own["own"].as_bool(),
            own["published"].as_u64()
        ),
        (Some("# Demo"), Some(true), Some(2))
    );
    // Where its relative links and images resolve: the Release's tag, the
    // README's folder in the repository.
    assert_eq!(
        (own["tag"].as_str(), own["folder"].as_str()),
        (Some("v1"), Some("extensions/demo"))
    );
    let (_, shared) = send(
        &daemon,
        "GET",
        "/marketplace/readme?source=acme/suite&id=extras",
        None,
    )
    .await;
    assert_eq!(
        (shared["markdown"].as_str(), shared["own"].as_bool()),
        (Some("# The suite"), Some(false))
    );
    assert_eq!(
        (shared["tag"].as_str(), shared["folder"].as_str()),
        (Some("v1"), Some(""))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn each_incompatible_version_says_why() {
    let source = FakeSource::start().await;
    let mut newer = Publish::new("newer", "1.0.0");
    newer.contract = "99.0".into();
    let mut older = Publish::new("older", "1.0.0");
    older.contract = "0.0".into();
    let mut elsewhere = Publish::new("elsewhere", "1.0.0");
    // A platform that is not this one's.
    elsewhere.targets = if cfg!(target_os = "macos") {
        vec!["x86_64-unknown-linux-gnu"]
    } else {
        vec!["aarch64-apple-darwin"]
    };
    source.repo("acme/mixed", |r| {
        r.releases = vec![release(
            "v1",
            &[
                newer,
                older,
                elsewhere,
                Publish::new("test", "1.0.0"),
                Publish::new("fits", "1.0.0"),
            ],
        )];
    });
    let daemon = daemon_reading(&source, Refusal::Nothing).await;
    add_source(&daemon, "acme/mixed").await;

    let (_, market) = send(&daemon, "GET", "/marketplace", None).await;

    let why = |id: &str| listing(&market, id)["versions"][0]["incompatibility"]["short"].clone();
    assert_eq!(why("newer"), "Built for a newer PDO");
    assert_eq!(why("older"), "Built for an older PDO");
    assert_eq!(why("elsewhere"), "No build for this platform");
    assert_eq!(why("test"), "Compiled in this PDO");
    assert!(listing(&market, "fits")["versions"][0]["incompatibility"].is_null());
    let (status, body) = send(
        &daemon,
        "POST",
        "/marketplace/install",
        Some(install_body("acme/mixed", "newer", "1.0.0", true)),
    )
    .await;
    assert_eq!(
        (status, body["error"].as_str()),
        (422, Some("incompatible_version"))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_source_that_fails_shows_its_error_and_hides_nothing_of_the_others() {
    let source = FakeSource::start().await;
    source.repo("acme/good", |r| {
        r.releases = vec![release("v1", &[Publish::new("demo", "1.0.0")])];
    });
    source.repo("acme/down", |r| r.broken = Some(500));
    source.repo("acme/secret", |r| {
        r.token = Some("right".into());
        r.releases = vec![release("v1", &[Publish::new("hidden", "1.0.0")])];
    });
    source.repo("acme/malformed", |r| {
        let mut bad = release("v2", &[]);
        bad.assets
            .push(("broken.manifest.json".into(), b"{ not json".to_vec()));
        r.releases = vec![bad, release("v1", &[Publish::new("older-good", "1.0.0")])];
    });
    let daemon = daemon_reading(&source, Refusal::Nothing).await;
    for repo in ["acme/good", "acme/down", "acme/secret", "acme/malformed"] {
        add_source(&daemon, repo).await;
    }

    let (_, sources) = send(&daemon, "GET", "/extension-sources", None).await;
    let of = |repo: &str| {
        sources
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["repo"] == repo)
            .unwrap()
            .clone()
    };

    assert!(of("acme/good")["error"].is_null());
    assert!(
        of("acme/down")["error"].as_str().unwrap().contains("500"),
        "{sources}"
    );
    assert!(
        of("acme/secret")["error"].as_str().unwrap().contains("401"),
        "{sources}"
    );
    assert!(of("acme/malformed")["error"].is_null());
    assert_eq!(
        of("acme/malformed")["problems"].as_array().unwrap().len(),
        1,
        "{sources}"
    );
    let (_, market) = send(&daemon, "GET", "/marketplace", None).await;
    let ids: Vec<&str> = market["extensions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["demo", "older-good"]);
}

// ---- the token of a private Source -------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn a_private_source_is_read_with_its_token_which_is_never_returned() {
    let source = FakeSource::start().await;
    source.repo("acme/private", |r| {
        r.token = Some("s3cret-token".into());
        r.releases = vec![release("v1", &[Publish::new("demo", "1.0.0")])];
    });
    let daemon = daemon_reading(&source, Refusal::Nothing).await;

    let (status, bad) = send(
        &daemon,
        "POST",
        "/extension-sources",
        Some(json!({"repo": "acme/private", "token": "wrong"})),
    )
    .await;
    assert_eq!(status, 201);
    assert_eq!(bad["access"], "private");
    assert!(
        bad["error"].as_str().unwrap().contains("refused the token"),
        "{bad}"
    );

    let (_, fixed) = send(
        &daemon,
        "PUT",
        "/extension-sources/acme/private/token",
        Some(json!({"token": "s3cret-token"})),
    )
    .await;
    assert!(fixed["error"].is_null(), "{fixed}");
    assert_eq!(fixed["extension_count"], 1);

    let (_, sources) = send(&daemon, "GET", "/extension-sources", None).await;
    let (_, market) = send(&daemon, "GET", "/marketplace", None).await;
    for body in [
        sources.to_string(),
        market.to_string(),
        fixed.to_string(),
        bad.to_string(),
    ] {
        assert!(
            !body.contains("s3cret-token") && !body.contains("wrong"),
            "{body}"
        );
    }
    // The private Source installs through the API with the token.
    let (status, view) = send(
        &daemon,
        "POST",
        "/marketplace/install",
        Some(install_body("acme/private", "demo", "1.0.0", true)),
    )
    .await;
    assert_eq!(status, 201, "{view}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_token_is_kept_in_a_private_file_and_not_in_the_list_of_sources() {
    let source = FakeSource::start().await;
    source.repo("acme/private", |r| {
        r.token = Some("s3cret-token".into());
        r.releases = vec![release("v1", &[Publish::new("demo", "1.0.0")])];
    });
    let daemon = daemon_reading(&source, Refusal::Nothing).await;
    send(
        &daemon,
        "POST",
        "/extension-sources",
        Some(json!({"repo": "acme/private", "token": "s3cret-token"})),
    )
    .await;

    let folder = daemon.home().join(".pdo/extension-sources");
    let list = std::fs::read_to_string(folder.join("sources.json")).unwrap();
    assert!(!list.contains("s3cret-token"), "{list}");
    assert!(std::fs::read_to_string(folder.join("tokens.json"))
        .unwrap()
        .contains("s3cret-token"));
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(folder.join("tokens.json"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

// ---- the install ----------------------------------------------------------------------

async fn fake_demo_source() -> (FakeSource, TestDaemon) {
    let source = FakeSource::start().await;
    source.repo("acme/tools", |r| {
        r.releases = vec![release("v1", &[Publish::new("demo", "1.0.0")])];
    });
    let daemon = daemon_reading(&source, Refusal::Nothing).await;
    add_source(&daemon, "acme/tools").await;
    (source, daemon)
}

#[tokio::test(flavor = "multi_thread")]
async fn an_install_asks_for_the_confirmation_then_runs_the_extension() {
    let (_source, daemon) = fake_demo_source().await;

    let (status, refused) = send(
        &daemon,
        "POST",
        "/marketplace/install",
        Some(install_body("acme/tools", "demo", "1.0.0", false)),
    )
    .await;
    assert_eq!(
        (status, refused["error"].as_str()),
        (422, Some("confirmation_required"))
    );
    assert_eq!(
        refused["capabilities"],
        json!(["add screens", "serve routes"])
    );
    assert!(installed_ids(&extensions(&daemon).await).is_empty());

    let (status, view) = send(
        &daemon,
        "POST",
        "/marketplace/install",
        Some(install_body("acme/tools", "demo", "1.0.0", true)),
    )
    .await;

    assert_eq!(status, 201, "{view}");
    assert_eq!(
        (
            view["id"].as_str(),
            view["state"].as_str(),
            view["source"].as_str()
        ),
        (Some("demo"), Some("running"), Some("acme/tools"))
    );
    let (status, _) = http_get(&daemon, "/ext/demo/whoami").await;
    assert_eq!(status, 200);
    let (_, market) = send(&daemon, "GET", "/marketplace", None).await;
    assert_eq!(listing(&market, "demo")["installed"]["version"], "1.0.0");
    let (again, body) = send(
        &daemon,
        "POST",
        "/marketplace/install",
        Some(install_body("acme/tools", "demo", "1.0.0", true)),
    )
    .await;
    assert_eq!((again, body["error"].as_str()), (409, Some("id_taken")));
}

async fn nothing_installed_after(source: &FakeSource, publish: Publish<'_>, expect_error: &str) {
    source.repo("acme/broken", |r| {
        r.releases = vec![release("v1", &[publish])]
    });
    let daemon = daemon_reading(source, Refusal::Nothing).await;
    add_source(&daemon, "acme/broken").await;
    let id = "demo";

    let (status, body) = send(
        &daemon,
        "POST",
        "/marketplace/install",
        Some(install_body("acme/broken", id, "1.0.0", true)),
    )
    .await;

    assert_eq!(
        (status, body["error"].as_str()),
        (422, Some(expect_error)),
        "{body}"
    );
    assert!(installed_ids(&extensions(&daemon).await).is_empty());
    assert_eq!(http_get(&daemon, "/ext/demo/whoami").await.0, 404);
    let bin = daemon.home().join(".pdo/extension-bin");
    let leftovers: Vec<_> = std::fs::read_dir(&bin)
        .map(|d| d.flatten().map(|e| e.file_name()).collect())
        .unwrap_or_default();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_that_does_not_match_the_manifest_installs_nothing() {
    let source = FakeSource::start().await;
    let mut publish = Publish::new("demo", "1.0.0");
    publish.corrupt = Some(b"#!/bin/sh\nexit 0\n".to_vec());
    nothing_installed_after(&source, publish, "download_mismatch").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_executable_that_declares_another_extension_than_published_is_refused() {
    let source = FakeSource::start().await;
    let mut publish = Publish::new("demo", "1.0.0");
    publish.declares_version = Some("9.9.9");
    nothing_installed_after(&source, publish, "invalid_extension").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn hooks_the_executable_declares_must_be_the_published_ones() {
    let source = FakeSource::start().await;
    let mut publish = Publish::new("demo", "1.0.0");
    publish.hooks = vec!["authorize"];
    nothing_installed_after(&source, publish, "invalid_extension").await;
}

// ---- removing a Source ----------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn removing_a_source_keeps_its_installed_extensions_running_without_a_source() {
    let (_source, daemon) = fake_demo_source().await;
    send(
        &daemon,
        "POST",
        "/marketplace/install",
        Some(install_body("acme/tools", "demo", "1.0.0", true)),
    )
    .await;

    let (status, _) = send(&daemon, "DELETE", "/extension-sources/acme/tools", None).await;

    assert_eq!(status, 204);
    let listed = extensions(&daemon).await;
    let demo = listed
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == "demo")
        .unwrap();
    assert_eq!(
        (demo["state"].as_str(), demo["source"].as_str()),
        (Some("running"), Some("No Source"))
    );
    assert_eq!(http_get(&daemon, "/ext/demo/whoami").await.0, 200);
    let (_, sources) = send(&daemon, "GET", "/extension-sources", None).await;
    assert_eq!(sources, json!([]));
    let (_, market) = send(&daemon, "GET", "/marketplace", None).await;
    assert_eq!(market, json!({"extensions": []}));
    let (gone, body) = send(&daemon, "DELETE", "/extension-sources/acme/tools", None).await;
    assert_eq!((gone, body["error"].as_str()), (404, Some("not_found")));
}

// ---- rights -----------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn an_actor_who_may_not_manage_sources_or_install_is_told_so() {
    let source = FakeSource::start().await;
    source.repo("acme/tools", |r| {
        r.releases = vec![release("v1", &[Publish::new("demo", "1.0.0")])];
    });
    let daemon = daemon_reading(
        &source,
        Refusal::Only(ResourceKind::ExtensionSource, Verb::Create),
    )
    .await;
    let (status, body) = add_source(&daemon, "acme/tools").await;
    assert_eq!(
        (status, body["error"].as_str()),
        (403, Some("operation_refused")),
        "{body}"
    );
    assert_eq!(
        send(&daemon, "GET", "/extension-sources", None).await.1,
        json!([])
    );

    let daemon = daemon_reading(
        &source,
        Refusal::Only(ResourceKind::InstalledExtension, Verb::Create),
    )
    .await;
    add_source(&daemon, "acme/tools").await;
    let (status, body) = send(
        &daemon,
        "POST",
        "/marketplace/install",
        Some(install_body("acme/tools", "demo", "1.0.0", true)),
    )
    .await;
    assert_eq!(
        (status, body["error"].as_str()),
        (403, Some("operation_refused")),
        "{body}"
    );
    assert!(installed_ids(&extensions(&daemon).await).is_empty());
}

// ---- the CLI ------------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn the_cli_shows_the_same_data_and_installs_with_an_explicit_flag() {
    let source = FakeSource::start().await;
    source.repo("acme/tools", |r| {
        r.releases = vec![release("v1", &[Publish::new("demo", "1.0.0")])];
    });
    let daemon = daemon_reading(&source, Refusal::Nothing).await;
    let url = daemon.url();
    let cwd = PathBuf::from(".");

    let added = pdo_in(
        &url,
        &cwd,
        &["ext", "source", "add", "acme/tools", "--json"],
    )
    .await
    .json();
    assert_eq!(
        (added["repo"].as_str(), added["extension_count"].as_u64()),
        (Some("acme/tools"), Some(1))
    );
    let listed = pdo_in(&url, &cwd, &["ext", "source", "list", "--json"])
        .await
        .json();
    assert_eq!(
        listed,
        send(&daemon, "GET", "/extension-sources", None).await.1
    );

    let available = pdo_in(&url, &cwd, &["ext", "available", "--json"])
        .await
        .json();
    assert_eq!(
        available,
        send(&daemon, "GET", "/marketplace", None).await.1
    );
    let table = pdo_in(&url, &cwd, &["ext", "available"]).await;
    assert!(
        table
            .ok()
            .contains("demo\t1.0.0\tacme/tools\tcompatible\tnot installed"),
        "{}",
        table.stdout
    );

    let unconfirmed = pdo_in(&url, &cwd, &["ext", "install", "demo"]).await;
    assert_eq!(unconfirmed.code, Some(1));
    assert!(
        unconfirmed.stderr.contains("serve routes")
            && unconfirmed.stderr.contains("--accept-capabilities"),
        "{}",
        unconfirmed.stderr
    );
    assert!(installed_ids(&extensions(&daemon).await).is_empty());

    let installed = pdo_in(
        &url,
        &cwd,
        &["ext", "install", "demo", "--accept-capabilities", "--json"],
    )
    .await
    .json();
    assert_eq!(installed["id"], "demo");
    let table = pdo_in(&url, &cwd, &["ext", "list"]).await;
    assert!(
        table
            .ok()
            .contains("demo\tinstalled\t1.0.0\trunning\tacme/tools"),
        "{}",
        table.stdout
    );

    let removed = pdo_in(
        &url,
        &cwd,
        &["ext", "source", "remove", "acme/tools", "--json"],
    )
    .await
    .json();
    assert_eq!(removed, json!({"repo": "acme/tools", "removed": true}));
    let table = pdo_in(&url, &cwd, &["ext", "list"]).await;
    assert!(
        table
            .ok()
            .contains("demo\tinstalled\t1.0.0\trunning\tNo Source"),
        "{}",
        table.stdout
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn reading_again_picks_up_a_new_release_of_one_source_or_of_all() {
    let (source, daemon) = fake_demo_source().await;
    source.repo("acme/tools", |r| {
        r.releases
            .insert(0, release("v2", &[Publish::new("demo", "2.0.0")]));
    });
    let (_, market) = send(&daemon, "GET", "/marketplace", None).await;
    assert_eq!(versions(listing(&market, "demo")), ["1.0.0"]);

    let (status, one) = send(
        &daemon,
        "POST",
        "/extension-sources/acme/tools/refresh",
        None,
    )
    .await;
    assert_eq!((status, one["extension_count"].as_u64()), (200, Some(1)));
    let (_, market) = send(&daemon, "GET", "/marketplace", None).await;
    assert_eq!(versions(listing(&market, "demo")), ["2.0.0", "1.0.0"]);

    let (status, all) = send(&daemon, "POST", "/extension-sources/refresh", None).await;
    assert_eq!((status, all.as_array().map(Vec::len)), (200, Some(1)));
    let (status, body) = send(
        &daemon,
        "POST",
        "/extension-sources/acme/nope/refresh",
        None,
    )
    .await;
    assert_eq!((status, body["error"].as_str()), (404, Some("not_found")));
}
