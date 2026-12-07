//! CORE-456 and CORE-473 against the real daemon and a fake Source: no network,
//! a look-alike on localhost serves the index of a GitHub repository (raw file
//! or API), the index of an address Source, and the files they list.
//!
//! The extensions a Source publishes are the test executable
//! (`examples/fake_extension.rs`) behind a one-line script that sets what it
//! declares, so every case (a mismatching handshake, a corrupt download) is a
//! publication the fake builds.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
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

/// What a Source serves. A GitHub repository is keyed `owner/name`; a Source
/// given by its address is keyed `mirror/<name>` and its index is at
/// `<base>/mirror/<name>/index.json`.
#[derive(Default)]
pub(crate) struct Repo {
    /// The token a private Source wants.
    pub(crate) token: Option<String>,
    /// `Some(status)`: every call answers that status.
    pub(crate) broken: Option<u16>,
    /// Newest first.
    pub(crate) releases: Vec<Release>,
    /// Files served next to the binaries, by name (`<id>-README.md` is the
    /// README of `<id>`).
    pub(crate) files: BTreeMap<String, String>,
    /// Served in place of the index the releases make.
    pub(crate) raw_index: Option<Vec<u8>>,
    /// The `format` of the index.
    pub(crate) format: Option<u32>,
    /// Where the files are served from, when it is not the host of the index.
    pub(crate) files_base: Option<String>,
}

/// A file a Source serves: its name and its bytes.
type Asset = (String, Vec<u8>);

/// What one publication adds to the index, and the files it adds.
pub(crate) struct Release {
    assets: Vec<Asset>,
    /// `(extension id, one entry of its `versions`)`; `@FILE/` stands for the
    /// folder the files are served from.
    entries: Vec<(String, Value)>,
}

#[derive(Default)]
struct World {
    repos: BTreeMap<String, Repo>,
    /// Every request: its path and its `Authorization` header.
    requests: Vec<(String, Option<String>)>,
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
            .route("/{owner}/{name}/HEAD/pdo-index.json", get(raw_index))
            .route(
                "/repos/{owner}/{name}/contents/pdo-index.json",
                get(api_index),
            )
            .route("/mirror/{name}/index.json", get(mirror_index))
            .route("/files/{owner}/{name}/{file}", get(file))
            .with_state((base.clone(), world.clone()));
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        Self { base, world }
    }

    pub(crate) fn repo(&self, name: &str, build: impl FnOnce(&mut Repo)) {
        let mut world = self.world.lock().unwrap();
        build(world.repos.entry(name.to_string()).or_default());
    }

    /// The address of the index of the Source `mirror/<name>`.
    pub(crate) fn mirror_address(&self, name: &str) -> String {
        format!("{}/mirror/{name}/index.json", self.base)
    }

    /// The same server under another host name: a file there is on another host.
    pub(crate) fn other_host(&self) -> String {
        self.base.replace("127.0.0.1", "localhost")
    }

    /// The `Authorization` headers the requests for `path` carried.
    pub(crate) fn authorizations(&self, path_contains: &str) -> Vec<Option<String>> {
        self.world
            .lock()
            .unwrap()
            .requests
            .iter()
            .filter(|(path, _)| path.contains(path_contains))
            .map(|(_, auth)| auth.clone())
            .collect()
    }
}

type Ctx = State<(String, Shared)>;

/// `Err` with the answer a call to `repo` gets before anything else: broken,
/// or a missing / wrong token.
fn gate(world: &Shared, repo: &str, path: &str, headers: &HeaderMap) -> Result<(), Box<Response>> {
    let mut world = world.lock().unwrap();
    let auth = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    world.requests.push((path.to_string(), auth.clone()));
    let Some(found) = world.repos.get(repo) else {
        return Err(Box::new(StatusCode::NOT_FOUND.into_response()));
    };
    if let Some(status) = found.broken {
        return Err(Box::new(
            StatusCode::from_u16(status).unwrap().into_response(),
        ));
    }
    if let Some(token) = &found.token {
        if auth.as_deref() != Some(&format!("Bearer {token}")) {
            return Err(Box::new(StatusCode::UNAUTHORIZED.into_response()));
        }
    }
    Ok(())
}

/// The index the releases of `repo` make: each extension once, its versions in
/// the order of the releases.
fn index_of(world: &Shared, base: &str, repo: &str) -> Vec<u8> {
    let world = world.lock().unwrap();
    let found = &world.repos[repo];
    if let Some(raw) = &found.raw_index {
        return raw.clone();
    }
    let files = format!(
        "{}/files/{repo}",
        found.files_base.as_deref().unwrap_or(base)
    );
    let mut extensions: Vec<(String, Vec<Value>)> = Vec::new();
    for (id, version) in found.releases.iter().flat_map(|r| &r.entries) {
        match extensions.iter_mut().find(|(known, _)| known == id) {
            Some((_, versions)) => versions.push(version.clone()),
            None => extensions.push((id.clone(), vec![version.clone()])),
        }
    }
    let extensions: Vec<Value> = extensions
        .into_iter()
        .map(|(id, versions)| {
            let mut entry = json!({"id": id, "name": id, "description": format!("{id} does one thing."),
                "versions": versions});
            if found.files.contains_key(&format!("{id}-README.md")) {
                entry["readme"] = json!(format!("@FILE/{id}-README.md"));
            }
            entry
        })
        .collect();
    let index = json!({"format": found.format.unwrap_or(1), "extensions": extensions});
    index.to_string().replace("@FILE", &files).into_bytes()
}

async fn raw_index(
    State((base, world)): Ctx,
    Path((owner, name)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let repo = format!("{owner}/{name}");
    // A private repository has no public raw file.
    let private = world
        .lock()
        .unwrap()
        .repos
        .get(&repo)
        .is_some_and(|r| r.token.is_some());
    if private {
        world
            .lock()
            .unwrap()
            .requests
            .push((format!("/raw/{repo}"), None));
        return StatusCode::NOT_FOUND.into_response();
    }
    if let Err(answer) = gate(&world, &repo, &format!("/raw/{repo}"), &headers) {
        return *answer;
    }
    index_of(&world, &base, &repo).into_response()
}

async fn api_index(
    State((base, world)): Ctx,
    Path((owner, name)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let repo = format!("{owner}/{name}");
    if let Err(answer) = gate(&world, &repo, &format!("/api/{repo}"), &headers) {
        return *answer;
    }
    index_of(&world, &base, &repo).into_response()
}

async fn mirror_index(
    State((base, world)): Ctx,
    Path(name): Path<String>,
    headers: HeaderMap,
) -> Response {
    let repo = format!("mirror/{name}");
    if let Err(answer) = gate(
        &world,
        &repo,
        &format!("/mirror/{name}/index.json"),
        &headers,
    ) {
        return *answer;
    }
    index_of(&world, &base, &repo).into_response()
}

async fn file(
    State((_, world)): Ctx,
    Path((owner, name, file)): Path<(String, String, String)>,
    headers: HeaderMap,
) -> Response {
    let repo = format!("{owner}/{name}");
    // Files are served to anyone: the tests read, in `authorizations`, whether
    // the token went along.
    let mut world = world.lock().unwrap();
    let auth = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    world.requests.push((format!("/files/{repo}/{file}"), auth));
    let Some(found) = world.repos.get(&repo) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if let Some(text) = found.files.get(&file) {
        return text.clone().into_response();
    }
    found
        .releases
        .iter()
        .flat_map(|r| &r.assets)
        .find(|(asset, _)| *asset == file)
        .map_or_else(
            || StatusCode::NOT_FOUND.into_response(),
            |(_, bytes)| bytes.clone().into_response(),
        )
}

// ---- the publications the fake makes --------------------------------------------

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// What an extension publication is made of; `Default` is a good one.
pub(crate) struct Publish<'a> {
    pub(crate) id: &'a str,
    pub(crate) version: &'a str,
    pub(crate) contract: String,
    /// The hooks the index announces (`None`: the entry has no `hooks`); the
    /// executable declares `on_event`.
    pub(crate) hooks: Option<Vec<&'a str>>,
    /// The entry still carries the author-written `capabilities` of before.
    pub(crate) legacy_capabilities: bool,
    /// What the index says the version adds. By default what the fake
    /// executable adds: its web addresses (its UI bundle fills no location).
    pub(crate) adds: Value,
    pub(crate) targets: Vec<&'a str>,
    /// The version the executable declares, when it is not the published one.
    pub(crate) declares_version: Option<&'a str>,
    /// Bytes served in place of the executable the digest was computed on
    /// (padded to the same size: only the digest tells).
    pub(crate) corrupt: Option<Vec<u8>>,
    /// The executable is served cut short: its size is not the announced one.
    pub(crate) truncated: bool,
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
            hooks: Some(vec!["on_event"]),
            legacy_capabilities: false,
            adds: json!({"web_addresses": ["/whoami"]}),
            targets: TARGETS.to_vec(),
            declares_version: None,
            corrupt: None,
            truncated: false,
            declares_hooks: None,
            exits_at_start: false,
        }
    }

    /// The files of one publication of this extension, and its entry in the index.
    fn made(&self) -> (Vec<Asset>, (String, Value)) {
        let id = self.id;
        let version = self.version;
        let script = format!(
            "#!/bin/sh\nexport FAKE_ID='{id}' FAKE_NAME='{id}' FAKE_VERSION='{}' FAKE_HOOKS='{}'{}\nexec '{}'\n",
            self.declares_version.unwrap_or(version),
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
        let script_len = script.len();
        let ui = format!("// ui of {id} {version}").into_bytes();
        let executables: Value = self
            .targets
            .iter()
            .map(|t| {
                (
                    t.to_string(),
                    json!({"url": format!("@FILE/{id}-{version}-{t}"),
                           "sha256": sha256(&script), "size": script.len()}),
                )
            })
            .collect::<serde_json::Map<_, _>>()
            .into();
        let mut entry = json!({
            "version": version, "contract": self.contract,
            "adds": self.adds, "published_at": "2026-12-05T10:00:00Z",
            "ui": {"url": format!("@FILE/{id}-{version}-ui.js"), "sha256": sha256(&ui), "size": ui.len()},
            "executables": executables,
        });
        if let Some(hooks) = &self.hooks {
            entry["hooks"] = json!(hooks);
        }
        if self.legacy_capabilities {
            entry["capabilities"] = json!(["read events", "serve routes"]);
        }
        let mut served = self.corrupt.clone().unwrap_or(script);
        if self.corrupt.is_some() {
            served.resize(served.len().max(script_len), b' ');
        }
        if self.truncated {
            served.truncate(served.len() / 2);
        }
        let mut assets = vec![(format!("{id}-{version}-ui.js"), ui)];
        for t in &self.targets {
            assets.push((format!("{id}-{version}-{t}"), served.clone()));
        }
        (assets, (id.to_string(), entry))
    }
}

pub(crate) fn release(_tag: &str, publishes: &[Publish]) -> Release {
    let (assets, entries): (Vec<_>, Vec<_>) = publishes.iter().map(Publish::made).unzip();
    Release {
        assets: assets.into_iter().flatten().collect(),
        entries,
    }
}

// ---- the daemon -------------------------------------------------------------------

pub(crate) static ENV: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub(crate) async fn daemon_reading(source: &FakeSource, refusal: Refusal) -> TestDaemon {
    let _env = ENV.lock().await;
    std::env::set_var("PDO_EXTENSION_SOURCE_API", &source.base);
    std::env::set_var("PDO_EXTENSION_SOURCE_RAW", &source.base);
    let daemon =
        TestDaemon::spawn_with_extensions(|_| Ok(()), TestExtension::new(refusal).0.boxed())
            .await
            .unwrap();
    std::env::remove_var("PDO_EXTENSION_SOURCE_API");
    std::env::remove_var("PDO_EXTENSION_SOURCE_RAW");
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
    assert_eq!(demo["versions"][0]["powers"], demo_powers());
    assert_eq!(
        demo["versions"][0]["adds"]["web_addresses"],
        json!(["/whoami"])
    );
    assert_eq!(demo["versions"][0]["hooks"], json!(["on_event"]));
    assert_eq!(demo["versions"][0]["published_at"], "2026-12-05T10:00:00Z");
    let (again, body) = add_source(&daemon, "acme/tools").await;
    assert_eq!(
        (again, body["error"].as_str()),
        (409, Some("source_already_added"))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_source_may_list_several_extensions_each_with_its_own_readme_at_its_address() {
    let source = FakeSource::start().await;
    source.repo("acme/suite", |r| {
        r.releases = vec![release(
            "v1",
            &[
                Publish::new("demo", "1.0.0"),
                Publish::new("extras", "2.3.0"),
            ],
        )];
        r.files.insert("demo-README.md".into(), "# Demo".into());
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
        "/marketplace/readme?source=acme%2Fsuite&id=demo",
        None,
    )
    .await;
    assert_eq!(own["markdown"], "# Demo");
    // Where its relative links and images resolve: the address it was read at.
    assert_eq!(
        own["base"].as_str(),
        Some(format!("{}/files/acme/suite/demo-README.md", source.base).as_str())
    );
    let (status, none) = send(
        &daemon,
        "GET",
        "/marketplace/readme?source=acme%2Fsuite&id=extras",
        None,
    )
    .await;
    assert_eq!((status, none["error"].as_str()), (404, Some("not_found")));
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
        r.raw_index = Some(b"{ not json".to_vec())
    });
    source.repo("acme/future", |r| {
        r.format = Some(2);
        r.releases = vec![release("v1", &[Publish::new("later", "1.0.0")])];
    });
    source.repo("acme/twice", |r| {
        r.releases = vec![
            release("v1", &[Publish::new("again", "1.0.0")]),
            release("v1b", &[Publish::new("again", "1.0.0")]),
        ];
    });
    source.repo("acme/other-good", |r| {
        r.releases = vec![release("v1", &[Publish::new("fine", "1.0.0")])];
    });
    let daemon = daemon_reading(&source, Refusal::Nothing).await;
    let all = [
        "acme/good",
        "acme/down",
        "acme/secret",
        "acme/malformed",
        "acme/future",
        "acme/twice",
        "acme/missing",
        "acme/other-good",
    ];
    for repo in all {
        add_source(&daemon, repo).await;
    }

    let (_, sources) = send(&daemon, "GET", "/extension-sources", None).await;
    let error_of = |repo: &str| {
        sources
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["repo"] == repo)
            .unwrap()["error"]
            .as_str()
            .map(str::to_string)
    };

    assert_eq!(error_of("acme/good"), None);
    assert_eq!(error_of("acme/other-good"), None);
    for (repo, says) in [
        ("acme/down", "500"),
        ("acme/secret", "404"),
        ("acme/malformed", "not one PDO reads"),
        ("acme/future", "format 2"),
        ("acme/twice", "twice"),
        ("acme/missing", "404"),
    ] {
        let error = error_of(repo).unwrap_or_else(|| panic!("{repo} has no error: {sources}"));
        assert!(error.contains(says), "{repo}: {error}");
    }
    let (_, market) = send(&daemon, "GET", "/marketplace", None).await;
    let ids: Vec<&str> = market["extensions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["demo", "fine"]);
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
        "/extension-sources/acme%2Fprivate/token",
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
    // The files come from the host of the index: the token went along.
    let sent = source.authorizations("/files/acme/private/demo-1.0.0-ui.js");
    assert_eq!(sent, [Some("Bearer s3cret-token".to_string())]);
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
    assert_eq!(refused["powers"], demo_powers());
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

/// What `Publish::new("demo", …)` will do in PDO, as the core writes it.
fn demo_powers() -> Value {
    json!({
        "lines": [
            {"group": "does", "label": "Is told of everything that happens: Runs, Nodes, edits", "origin": "on_event"},
            {"group": "adds", "label": "Answers its own web addresses, under /ext/", "origin": "routes"},
        ],
        "warning": {
            "title": "Runs with PDO's rights, unconfined",
            "text": "It can read and change everything PDO can on this machine, the other extensions' data and secrets included. Install it only from a Source you trust.",
        },
    })
}

/// The Marketplace's powers of the newest version of `id` in `acme/tools`.
async fn powers_of(source: &FakeSource, publish: Publish<'_>) -> Value {
    let id = publish.id.to_string();
    source.repo("acme/tools", |r| {
        r.releases = vec![release("v1", &[publish])]
    });
    let daemon = daemon_reading(source, Refusal::Nothing).await;
    add_source(&daemon, "acme/tools").await;
    let (_, market) = send(&daemon, "GET", "/marketplace", None).await;
    listing(&market, &id)["versions"][0]["powers"].clone()
}

fn origins(powers: &Value) -> Vec<(String, String)> {
    powers["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            (
                l["group"].as_str().unwrap().to_string(),
                l["origin"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_extension_that_answers_rights_is_singled_out_first() {
    let source = FakeSource::start().await;
    let mut publish = Publish::new("demo", "1.0.0");
    publish.hooks = Some(vec!["on_event", "on_tick", "authorize", "identify"]);
    let powers = powers_of(&source, publish).await;
    let pair = |g: &str, o: &str| (g.to_string(), o.to_string());
    assert_eq!(
        origins(&powers),
        [
            pair("rights", "authorize"),
            pair("rights", "identify"),
            pair("does", "on_event"),
            pair("does", "on_tick"),
            pair("adds", "routes"),
        ]
    );
    assert_eq!(powers["lines"][3]["unknown"], true);
    assert_eq!(
        powers["lines"][3]["label"],
        "Uses the hook on_tick, which this PDO cannot describe"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_extension_that_declares_no_hook_says_it_receives_them_all() {
    let source = FakeSource::start().await;
    let mut publish = Publish::new("demo", "1.0.0");
    publish.hooks = None;
    let powers = powers_of(&source, publish).await;
    assert_eq!(powers["lines"][0]["group"], "rights");
    assert_eq!(
        powers["lines"][0]["label"],
        "Receives every hook, those that decide rights included: it declares none"
    );
    assert_eq!(powers["lines"][0]["origin"], "no hook declared");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_index_that_still_carries_capabilities_is_not_refused_for_it() {
    let source = FakeSource::start().await;
    let mut publish = Publish::new("demo", "1.0.0");
    publish.legacy_capabilities = true;
    assert_eq!(powers_of(&source, publish).await, demo_powers());
}

#[tokio::test(flavor = "multi_thread")]
async fn settings_lists_the_powers_of_a_compiled_and_an_installed_extension_alike() {
    let (_source, daemon) = fake_demo_source().await;
    send(
        &daemon,
        "POST",
        "/marketplace/install",
        Some(install_body("acme/tools", "demo", "1.0.0", true)),
    )
    .await;
    let listed = extensions(&daemon).await;
    let all = listed.as_array().unwrap();
    let installed = all.iter().find(|e| e["id"] == "demo").unwrap();
    // The executable declares `on_event` and serves routes; its UI fills no
    // location of the top bar.
    let pair = |g: &str, o: &str| (g.to_string(), o.to_string());
    assert_eq!(
        origins(&installed["powers"]),
        [pair("does", "on_event"), pair("adds", "routes")]
    );
    let compiled = all.iter().find(|e| e["kind"] == "compiled").unwrap();
    assert_eq!(
        compiled["powers"]["warning"],
        installed["powers"]["warning"]
    );
    // The compiled test extension answers identity: it leads its list too.
    assert_eq!(
        (
            compiled["powers"]["lines"][0]["group"].as_str(),
            compiled["powers"]["lines"][0]["origin"].as_str()
        ),
        (Some("rights"), Some("identify"))
    );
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
async fn a_download_that_does_not_match_the_announced_digest_installs_nothing() {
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
    publish.hooks = Some(vec!["authorize"]);
    nothing_installed_after(&source, publish, "invalid_extension").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_executable_adds_must_be_what_the_index_says() {
    // The executable serves web addresses the index does not announce: the
    // Administrator confirmed less than it adds.
    let source = FakeSource::start().await;
    let mut publish = Publish::new("demo", "1.0.0");
    publish.adds = json!({});
    nothing_installed_after(&source, publish, "invalid_extension").await;
    // The index announces a screen the executable does not add.
    let source = FakeSource::start().await;
    let mut publish = Publish::new("demo", "1.0.0");
    publish.adds = json!({"screens": ["Home"], "web_addresses": ["/whoami"]});
    nothing_installed_after(&source, publish, "invalid_extension").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_cli_in_json_prints_the_daemon_s_refusal_of_a_confirmed_install() {
    // The index announces nothing added; the executable answers web addresses.
    let source = FakeSource::start().await;
    let mut publish = Publish::new("demo", "1.0.0");
    publish.adds = json!({});
    source.repo("acme/tools", |r| {
        r.releases = vec![release("v1", &[publish])]
    });
    let daemon = daemon_reading(&source, Refusal::Nothing).await;
    add_source(&daemon, "acme/tools").await;
    let (url, cwd) = (daemon.url(), PathBuf::from("."));
    let args = ["ext", "install", "demo", "--accept-capabilities"];

    let refused = pdo_in(&url, &cwd, &[&args[..], &["--json"]].concat()).await;

    assert_eq!(refused.code, Some(1));
    assert!(refused.stderr.is_empty(), "{}", refused.stderr);
    let body: Value = serde_json::from_str(&refused.stdout).unwrap();
    assert_eq!(body["error"], "invalid_extension", "{body}");
    let message = body["message"].as_str().unwrap_or_default();
    assert!(
        message.contains(
            "It adds: Answers its own web addresses, under /ext/ (routes). \
             The index announced: nothing."
        ),
        "{message}"
    );
    // Without `--json`, the same refusal is a text on stderr.
    let refused = pdo_in(&url, &cwd, &args).await;
    assert_eq!(refused.code, Some(1));
    assert!(
        refused.stdout.is_empty() && refused.stderr.contains(message),
        "{}",
        refused.stderr
    );
    assert!(installed_ids(&extensions(&daemon).await).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_that_is_not_the_announced_size_installs_nothing() {
    let source = FakeSource::start().await;
    let mut publish = Publish::new("demo", "1.0.0");
    publish.truncated = true;
    nothing_installed_after(&source, publish, "download_mismatch").await;
}

// ---- a Source given by its address ------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn a_source_given_by_the_address_of_its_index_lists_and_installs() {
    let source = FakeSource::start().await;
    source.repo("mirror/closed", |r| {
        r.releases = vec![release("v1", &[Publish::new("demo", "1.0.0")])];
        r.files
            .insert("demo-README.md".into(), "# From a mirror".into());
    });
    let daemon = daemon_reading(&source, Refusal::Nothing).await;
    let address = source.mirror_address("closed");

    let (status, view) = add_source(&daemon, &address).await;

    assert_eq!(status, 201, "{view}");
    assert_eq!(view["repo"], address.as_str());
    assert_eq!(view["extension_count"], 1);
    assert!(view["error"].is_null(), "{view}");
    let (_, market) = send(&daemon, "GET", "/marketplace", None).await;
    assert_eq!(listing(&market, "demo")["source"], address.as_str());
    let readme = send(
        &daemon,
        "GET",
        &format!("/marketplace/readme?source={}&id=demo", encoded(&address)),
        None,
    )
    .await
    .1;
    assert_eq!(readme["markdown"], "# From a mirror");
    let (status, view) = send(
        &daemon,
        "POST",
        "/marketplace/install",
        Some(install_body(&address, "demo", "1.0.0", true)),
    )
    .await;
    assert_eq!(status, 201, "{view}");
    assert_eq!(view["source"], address.as_str());
    assert_eq!(http_get(&daemon, "/ext/demo/whoami").await.0, 200);

    let path = format!("/extension-sources/{}", encoded(&address));
    let (status, _) = send(&daemon, "POST", &format!("{path}/refresh"), None).await;
    assert_eq!(status, 200);
    let (status, _) = send(&daemon, "DELETE", &path, None).await;
    assert_eq!(status, 204);
}

fn encoded(source: &str) -> String {
    reqwest::Url::parse_with_params("http://x/", [("s", source)])
        .unwrap()
        .query()
        .unwrap()
        .trim_start_matches("s=")
        .to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_source_that_is_neither_a_repository_nor_an_https_address_is_refused_with_what_is_accepted(
) {
    // `http://` is read to this machine only: any other host is refused.
    let daemon = TestDaemon::spawn_with_extensions(
        |_| Ok(()),
        TestExtension::new(Refusal::Nothing).0.boxed(),
    )
    .await
    .unwrap();

    for (input, says) in [
        (
            "http://mirror.example.org/index.json",
            "Only https addresses",
        ),
        ("acme", "Give owner/name"),
        ("ftp://mirror.example.org/index.json", "Give owner/name"),
        ("a b/c", "Give owner/name"),
    ] {
        let (status, body) = add_source(&daemon, input).await;
        assert_eq!(
            (status, body["error"].as_str()),
            (422, Some("invalid_request")),
            "{input}: {body}"
        );
        assert!(body["message"].as_str().unwrap().contains(says), "{body}");
    }
    assert_eq!(
        send(&daemon, "GET", "/extension-sources", None).await.1,
        json!([])
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_token_goes_to_the_host_of_the_index_and_to_no_other_host() {
    let source = FakeSource::start().await;
    source.repo("mirror/private", |r| {
        r.token = Some("s3cret-token".into());
        r.releases = vec![release("v1", &[Publish::new("demo", "1.0.0")])];
        // The files are on another host than the index.
        r.files_base = Some(source.other_host());
    });
    let daemon = daemon_reading(&source, Refusal::Nothing).await;
    let address = source.mirror_address("private");
    let (_, added) = send(
        &daemon,
        "POST",
        "/extension-sources",
        Some(json!({"repo": address, "token": "s3cret-token"})),
    )
    .await;
    assert!(added["error"].is_null(), "{added}");

    let (status, view) = send(
        &daemon,
        "POST",
        "/marketplace/install",
        Some(install_body(&address, "demo", "1.0.0", true)),
    )
    .await;

    assert_eq!(status, 201, "{view}");
    assert_eq!(
        source.authorizations("/mirror/private/index.json"),
        [Some("Bearer s3cret-token".to_string())],
        "the index is read with the token"
    );
    let files = source.authorizations("/files/mirror/private/");
    assert!(!files.is_empty());
    assert!(files.iter().all(Option::is_none), "{files:?}");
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

    let (status, _) = send(&daemon, "DELETE", "/extension-sources/acme%2Ftools", None).await;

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
    let (gone, body) = send(&daemon, "DELETE", "/extension-sources/acme%2Ftools", None).await;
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
        unconfirmed
            .stderr
            .contains("  - Answers its own web addresses, under /ext/  (routes)")
            && unconfirmed
                .stderr
                .contains("Runs with PDO's rights, unconfined: It can read and change")
            && unconfirmed.stderr.contains("--accept-capabilities"),
        "{}",
        unconfirmed.stderr
    );
    assert!(installed_ids(&extensions(&daemon).await).is_empty());
    // A script gets the refusal as JSON, with the same powers as the screen.
    let unconfirmed = pdo_in(&url, &cwd, &["ext", "install", "demo", "--json"]).await;
    assert_eq!(unconfirmed.code, Some(1));
    let refusal: Value = serde_json::from_str(&unconfirmed.stdout).unwrap();
    assert_eq!(refusal["error"], "confirmation_required");
    assert_eq!(
        refusal["powers"],
        listing(&available, "demo")["versions"][0]["powers"]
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
async fn reading_again_picks_up_a_new_version_of_one_source_or_of_all() {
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
        "/extension-sources/acme%2Ftools/refresh",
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
        "/extension-sources/acme%2Fnope/refresh",
        None,
    )
    .await;
    assert_eq!((status, body["error"].as_str()), (404, Some("not_found")));
}
