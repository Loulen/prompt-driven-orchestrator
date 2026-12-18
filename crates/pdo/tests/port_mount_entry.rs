//! The entry to a mount de port through PDO, on a real daemon with the test
//! extension: the entry link judged `page_mount` × `read`, the one-use
//! ticket traded for the mount's cookie, the way back through PDO without
//! it, the unmount that cuts every session; and the same-site guard of PDO's
//! origin, which refuses a mutating request a mount's script sends.

use reqwest::header::{LOCATION, SET_COOKIE};
use serde_json::{json, Value};

use crate::common::TestDaemon;
use crate::port_mounts::{client_for, mount_port, origin, start_app};
use crate::test_extension::gate::{Gate, SIGN_IN};
use crate::test_extension::{Control, Refusal, TestExtension, ACTOR_HEADER};

async fn daemon() -> (TestDaemon, Control) {
    let (ext, control) = TestExtension::new(Refusal::Nothing);
    let daemon = TestDaemon::spawn_with_extensions(|_| Ok(()), ext.boxed())
        .await
        .unwrap();
    (daemon, control)
}

const HOST: &str = "demo.pages.localhost";

/// `GET /pages/demo/open[?to=…]` as `actor`.
async fn open(daemon: &TestDaemon, actor: &str, to: Option<&str>) -> reqwest::Response {
    let mut request = client_for(daemon, HOST)
        .get(format!("{}/pages/demo/open", daemon.url()))
        .header(ACTOR_HEADER, actor);
    if let Some(to) = to {
        request = request.query(&[("to", to)]);
    }
    request.send().await.unwrap()
}

fn location(response: &reqwest::Response) -> String {
    response.headers()[LOCATION].to_str().unwrap().to_string()
}

/// The `name=value` of the response's cookie, if it set one.
fn cookie_of(response: &reqwest::Response) -> Option<String> {
    let set = response.headers().get(SET_COOKIE)?.to_str().unwrap();
    Some(set.split(';').next().unwrap().to_string())
}

/// `GET <path>` at the mount's origin, with `cookie` when given.
async fn at_mount(daemon: &TestDaemon, path: &str, cookie: Option<&str>) -> reqwest::Response {
    let mut request = client_for(daemon, HOST).get(format!("{}{path}", origin(daemon, HOST)));
    if let Some(cookie) = cookie {
        request = request.header("cookie", cookie);
    }
    request.send().await.unwrap()
}

#[tokio::test]
async fn a_reader_enters_by_a_one_use_ticket_and_a_refused_one_never_reaches_the_app() {
    let (daemon, control) = daemon().await;
    let (port, _app) = start_app().await;
    assert_eq!(mount_port(&daemon, "demo", port).await.status(), 201);
    control.set(Refusal::parse("page_mount:read~mallory").unwrap());

    // Refused: the usual refusal of a read, no ticket.
    let refused = open(&daemon, "mallory", None).await;
    assert_eq!(refused.status(), 403);
    assert!(refused.headers().get(LOCATION).is_none());
    // A person navigating reads a page, not the JSON.
    let page = client_for(&daemon, HOST)
        .get(format!("{}/pages/demo/open", daemon.url()))
        .header(ACTOR_HEADER, "mallory")
        .header("sec-fetch-mode", "navigate")
        .send()
        .await
        .unwrap();
    assert_eq!(page.status(), 403);
    assert!(page.headers()["content-type"]
        .to_str()
        .unwrap()
        .starts_with("text/html"));
    assert!(page
        .text()
        .await
        .unwrap()
        .contains("You can't open this app"));

    // Granted: a ticket, then the mount's cookie.
    let opened = open(&daemon, "alice", Some("/about")).await;
    assert_eq!(opened.status(), 302);
    let ticket = location(&opened);
    let enter = format!("{}/__pdo/enter?ticket=", origin(&daemon, HOST));
    assert!(ticket.starts_with(&enter), "{ticket}");
    assert!(ticket.ends_with("&to=/about"), "{ticket}");
    let client = client_for(&daemon, HOST);
    let entered = client.get(&ticket).send().await.unwrap();
    assert_eq!(entered.status(), 302);
    assert!(
        location(&entered).starts_with("/__pdo/check?to=/about&at="),
        "{}",
        location(&entered)
    );
    let set = entered.headers()[SET_COOKIE].to_str().unwrap();
    assert!(set.starts_with("__pdo_mount="), "{set}");
    for attribute in ["Path=/", "Max-Age=28800", "HttpOnly", "SameSite=Lax"] {
        assert!(set.contains(attribute), "{set}");
    }
    assert!(!set.contains("Domain"), "host-only: {set}");
    assert!(!set.contains("Secure"), "PDO is in http here: {set}");
    let cookie = cookie_of(&entered).unwrap();
    // The cookie came back: on to the page.
    let checked = at_mount(&daemon, "/__pdo/check?to=/about", Some(&cookie)).await;
    assert_eq!(checked.status(), 302);
    assert_eq!(location(&checked), "/about");
    let about = at_mount(&daemon, "/about", Some(&cookie)).await;
    assert_eq!(about.status(), 200);
    assert!(about.text().await.unwrap().contains("About the app"));

    // The ticket works once.
    let replayed = client.get(&ticket).send().await.unwrap();
    assert_eq!(replayed.status(), 403);
    assert!(cookie_of(&replayed).is_none());
    assert!(replayed.text().await.unwrap().contains("used already"));

    // A made-up cookie is no session.
    let forged = at_mount(&daemon, "/about", Some("__pdo_mount=forged")).await;
    assert_eq!(forged.status(), 302);
}

#[tokio::test]
async fn without_the_cookie_the_mount_sends_back_through_pdo_to_the_page_asked() {
    let (daemon, _control) = daemon().await;
    let (port, _app) = start_app().await;
    assert_eq!(mount_port(&daemon, "demo", port).await.status(), 201);
    let pdo = format!("http://localhost:{}", daemon.addr.port());

    let back = at_mount(&daemon, "/about?tab=2", None).await;
    assert_eq!(back.status(), 302);
    let open_link = location(&back);
    assert_eq!(
        open_link,
        format!("{pdo}/pages/demo/open?to=/about%3Ftab%3D2")
    );
    // Through PDO (reached at its own address), then the ticket, then the page.
    let client = client_for(&daemon, HOST);
    let opened = client
        .get(open_link.replace(&pdo, &daemon.url()))
        .header(ACTOR_HEADER, "alice")
        .send()
        .await
        .unwrap();
    assert_eq!(opened.status(), 302);
    let entered = client.get(location(&opened)).send().await.unwrap();
    assert!(location(&entered).starts_with("/__pdo/check?to=/about%3Ftab%3D2&at="));
    let cookie = cookie_of(&entered).unwrap();
    let checked = at_mount(&daemon, &location(&entered), Some(&cookie)).await;
    assert_eq!(location(&checked), "/about?tab=2");

    // A WebSocket cannot follow a redirection: a 401.
    let socket = client_for(&daemon, HOST)
        .get(format!("{}/ws", origin(&daemon, HOST)))
        .header("connection", "upgrade")
        .header("upgrade", "websocket")
        .header("sec-websocket-version", "13")
        .header("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==")
        .send()
        .await
        .unwrap();
    assert_eq!(socket.status(), 401);
}

#[tokio::test]
async fn a_ticket_only_sends_to_a_path_of_the_app() {
    let (daemon, _control) = daemon().await;
    let (port, _app) = start_app().await;
    assert_eq!(mount_port(&daemon, "demo", port).await.status(), 201);
    for to in ["https://evil.test/", "//evil.test/x", "/\\evil.test"] {
        let refused = open(&daemon, "alice", Some(to)).await;
        assert_eq!(refused.status(), 400, "{to}");
    }
    // A `to` added to the ticket's link is not the ticket's: ignored.
    let ticket = location(&open(&daemon, "alice", Some("/about")).await);
    let tampered = ticket.replace("&to=/about", "&to=https://evil.test/");
    let entered = client_for(&daemon, HOST)
        .get(tampered)
        .send()
        .await
        .unwrap();
    assert!(
        location(&entered).starts_with("/__pdo/check?to=/about&at="),
        "{}",
        location(&entered)
    );
}

#[tokio::test]
async fn unmounting_cuts_every_session_even_for_a_namesake_mounted_again() {
    let (daemon, _control) = daemon().await;
    let (port, _app) = start_app().await;
    assert_eq!(mount_port(&daemon, "demo", port).await.status(), 201);
    let ticket = location(&open(&daemon, "alice", None).await);
    let entered = client_for(&daemon, HOST).get(ticket).send().await.unwrap();
    let cookie = cookie_of(&entered).unwrap();
    assert_eq!(at_mount(&daemon, "/", Some(&cookie)).await.status(), 200);

    let unmounted = reqwest::Client::new()
        .delete(format!("{}/pages/demo", daemon.url()))
        .send()
        .await
        .unwrap();
    assert_eq!(unmounted.status(), 200);
    assert_eq!(at_mount(&daemon, "/", Some(&cookie)).await.status(), 404);

    assert_eq!(mount_port(&daemon, "demo", port).await.status(), 201);
    let again = at_mount(&daemon, "/", Some(&cookie)).await;
    assert_eq!(again.status(), 302, "the former session is gone");
}

#[tokio::test]
async fn the_cookie_is_secure_when_pdo_is_reached_in_https() {
    let (daemon, _control) = daemon().await;
    let (port, _app) = start_app().await;
    let put = reqwest::Client::new()
        .put(format!("{}/settings", daemon.url()))
        .json(&json!({ "public_url": "https://pdo.example.test" }))
        .send()
        .await
        .unwrap();
    assert_eq!(put.status(), 200);
    let domain = reqwest::Client::new()
        .put(format!("{}/settings", daemon.url()))
        .json(&json!({ "pages_domain": "pages.localhost" }))
        .send()
        .await
        .unwrap();
    assert_eq!(domain.status(), 200);
    assert_eq!(mount_port(&daemon, "demo", port).await.status(), 201);
    let ticket = location(&open(&daemon, "alice", None).await);
    assert!(
        ticket.starts_with("https://demo.pages.localhost/__pdo/enter?"),
        "{ticket}"
    );
    let plain = ticket.replace("https://demo.pages.localhost", &origin(&daemon, HOST));
    let mut set = None;
    // The routing reads the domain again within seconds.
    for _ in 0..50 {
        let entered = client_for(&daemon, HOST).get(&plain).send().await.unwrap();
        if let Some(cookie) = entered.headers().get(SET_COOKIE) {
            set = Some(cookie.to_str().unwrap().to_string());
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    let set = set.expect("the ticket was traded");
    assert!(set.contains("; Secure"), "{set}");
}

/// `POST /ext/test/commands` with `headers`: its status.
async fn post_command(daemon: &TestDaemon, headers: &[(&str, &str)]) -> u16 {
    let mut request = reqwest::Client::new()
        .post(format!("{}/ext/test/commands", daemon.url()))
        .json(&json!({ "from": "test" }));
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    request.send().await.unwrap().status().as_u16()
}

#[tokio::test]
async fn a_mutating_request_from_a_neighbour_or_foreign_site_is_refused_everywhere() {
    let (daemon, _control) = daemon().await;
    let mount_origin = origin(&daemon, HOST);
    let pdo = format!("http://localhost:{}", daemon.addr.port());

    // A mount's script, and an older browser that only sends `Origin`.
    assert_eq!(
        post_command(&daemon, &[("sec-fetch-site", "same-site")]).await,
        403
    );
    assert_eq!(
        post_command(&daemon, &[("sec-fetch-site", "cross-site")]).await,
        403
    );
    assert_eq!(
        post_command(&daemon, &[("origin", &mount_origin)]).await,
        403
    );
    let projects = reqwest::Client::new()
        .post(format!("{}/projects", daemon.url()))
        .header("sec-fetch-site", "same-site")
        .json(&json!({ "name": "P" }))
        .send()
        .await
        .unwrap();
    assert_eq!(projects.status(), 403);
    let error: Value = projects.json().await.unwrap();
    assert!(error["error"].as_str().unwrap().contains("another site"));
    let commands: Value = reqwest::get(format!("{}/ext/test/commands", daemon.url()))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(commands, json!([]), "nothing reached PDO");

    // PDO's interface, the CLI and the agents pass.
    assert_eq!(
        post_command(&daemon, &[("sec-fetch-site", "same-origin")]).await,
        200
    );
    assert_eq!(post_command(&daemon, &[("origin", &pdo)]).await, 200);
    assert_eq!(
        post_command(&daemon, &[("origin", &daemon.url())]).await,
        200
    );
    assert_eq!(post_command(&daemon, &[]).await, 200);
    // A read from anywhere passes.
    let read = reqwest::Client::new()
        .get(format!("{}/ext/test/commands", daemon.url()))
        .header("sec-fetch-site", "cross-site")
        .send()
        .await
        .unwrap();
    assert_eq!(read.status(), 200);
}

#[tokio::test]
async fn a_signed_out_browser_goes_to_sign_in_and_comes_back_to_the_entry_link() {
    let (daemon, control) = daemon().await;
    let (port, _app) = start_app().await;
    assert_eq!(mount_port(&daemon, "demo", port).await.status(), 201);
    control.set_gate(Gate::token("secret").redirecting());
    let navigation = client_for(&daemon, HOST)
        .get(format!("{}/pages/demo/open?to=/about", daemon.url()))
        .header("sec-fetch-mode", "navigate")
        .send()
        .await
        .unwrap();
    assert_eq!(navigation.status(), 302);
    assert_eq!(
        location(&navigation),
        format!("{SIGN_IN}?next=%2Fpages%2Fdemo%2Fopen%3Fto%3D%2Fabout")
    );
    // A script's call still gets the 401 the interface follows.
    let call = client_for(&daemon, HOST)
        .get(format!("{}/pages/demo/open", daemon.url()))
        .send()
        .await
        .unwrap();
    assert_eq!(call.status(), 401);
}

#[tokio::test]
async fn only_a_navigation_gets_a_ticket_and_only_for_its_own_mount() {
    let (daemon, _control) = daemon().await;
    let (port, _app) = start_app().await;
    assert_eq!(mount_port(&daemon, "demo", port).await.status(), 201);
    assert_eq!(mount_port(&daemon, "other", port).await.status(), 201);
    let script = client_for(&daemon, HOST)
        .get(format!("{}/pages/demo/open", daemon.url()))
        .header("sec-fetch-mode", "no-cors")
        .send()
        .await
        .unwrap();
    assert_eq!(script.status(), 403, "an image or a fetch gets no ticket");

    // The ticket of `other`, shown at `demo`'s origin, is refused and spent.
    let other = client_for(&daemon, "other.pages.localhost")
        .get(format!("{}/pages/other/open", daemon.url()))
        .send()
        .await
        .unwrap();
    let ticket = location(&other);
    let at_demo = ticket.replace("other.pages.localhost", HOST);
    let refused = client_for(&daemon, HOST).get(at_demo).send().await.unwrap();
    assert_eq!(refused.status(), 403);
    let spent = client_for(&daemon, "other.pages.localhost")
        .get(ticket)
        .send()
        .await
        .unwrap();
    assert_eq!(spent.status(), 403, "used once, even at the wrong mount");
}

#[tokio::test]
async fn a_planted_cookie_does_not_hide_the_session_and_a_reload_keeps_it() {
    let (daemon, _control) = daemon().await;
    let (port, _app) = start_app().await;
    assert_eq!(mount_port(&daemon, "demo", port).await.status(), 201);
    let ticket = location(&open(&daemon, "alice", Some("/about")).await);
    let client = client_for(&daemon, HOST);
    let cookie = cookie_of(&client.get(&ticket).send().await.unwrap()).unwrap();
    let both = format!("__pdo_mount=planted; {cookie}");
    assert_eq!(at_mount(&daemon, "/about", Some(&both)).await.status(), 200);
    // The spent link reloaded with the session: on to the page, no new cookie.
    let reload = client
        .get(&ticket)
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(reload.status(), 302);
    assert_eq!(location(&reload), "/about");
    assert!(cookie_of(&reload).is_none());
}

#[tokio::test]
async fn a_directory_mount_still_serves_its_file_named_open() {
    let (daemon, _control) = daemon().await;
    let pages = tempfile::tempdir().unwrap();
    std::fs::write(pages.path().join("open"), "the file named open").unwrap();
    let mounted = reqwest::Client::new()
        .post(format!("{}/pages", daemon.url()))
        .json(&json!({ "name": "docs", "directory": pages.path() }))
        .send()
        .await
        .unwrap();
    assert_eq!(mounted.status(), 201);
    let file = reqwest::get(format!("{}/pages/docs/open?to=a&to=b", daemon.url()))
        .await
        .unwrap();
    assert_eq!(file.status(), 200);
    assert_eq!(file.text().await.unwrap(), "the file named open");
}

#[tokio::test]
async fn a_websocket_from_a_neighbour_site_is_refused_at_pdo() {
    let (daemon, _control) = daemon().await;
    let socket = reqwest::Client::new()
        .get(format!("{}/ext/test/commands", daemon.url()))
        .header("connection", "upgrade")
        .header("upgrade", "websocket")
        .header("origin", origin(&daemon, HOST))
        .send()
        .await
        .unwrap();
    assert_eq!(socket.status(), 403);
}

#[tokio::test]
async fn a_browser_that_drops_the_cookie_reads_why_instead_of_looping_through_pdo() {
    let (daemon, _control) = daemon().await;
    let (port, _app) = start_app().await;
    assert_eq!(mount_port(&daemon, "demo", port).await.status(), 201);

    // A frame of another site: the cookie set by the ticket never comes back.
    let ticket = location(&open(&daemon, "alice", Some("/about")).await);
    let entered = client_for(&daemon, HOST).get(ticket).send().await.unwrap();
    assert!(cookie_of(&entered).is_some());
    let dropped = at_mount(&daemon, &location(&entered), None).await;
    assert_eq!(dropped.status(), 403);
    assert!(dropped.headers().get(LOCATION).is_none());
    let page = dropped.text().await.unwrap();
    assert!(page.contains("did not keep"), "{page}");
    assert!(
        page.contains("/pages/demo/open?to=/about\" target=\"_blank\""),
        "{page}"
    );

    // The same check much later (a reload, a bookmark): the session is gone,
    // back through PDO to the page.
    let late = at_mount(&daemon, "/__pdo/check?to=/about&at=1", None).await;
    assert_eq!(late.status(), 302);
    assert!(location(&late).ends_with("/pages/demo/open?to=/about"));

    // A `to` of another site is never followed.
    let cookie = cookie_of(&entered).unwrap();
    let away = at_mount(&daemon, "/__pdo/check?to=//evil.example", Some(&cookie)).await;
    assert_eq!(location(&away), "/");
}

/// The page served at the Public URL opens PDO's WebSockets without
/// `PDO_ALLOWED_WS_ORIGINS`: its origin is PDO's own. Another origin is still
/// refused.
#[tokio::test]
async fn the_public_url_s_page_opens_pdo_s_websockets() {
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    use tokio_tungstenite::tungstenite::Error;
    let (daemon, _control) = daemon().await;
    let public_url = origin(&daemon, "pdo.localhost");
    let put = reqwest::Client::new()
        .put(format!("{}/settings", daemon.url()))
        .json(&json!({ "public_url": public_url }))
        .send()
        .await
        .unwrap();
    assert_eq!(put.status(), 200);
    let status = |from: String| {
        let addr = daemon.addr;
        async move {
            let mut request = format!("ws://{addr}/ws").into_client_request().unwrap();
            request
                .headers_mut()
                .insert("origin", from.parse().unwrap());
            match tokio_tungstenite::connect_async(request).await {
                Ok((_ws, response)) => response.status().as_u16(),
                Err(Error::Http(response)) => response.status().as_u16(),
                Err(other) => panic!("upgrade of /ws: {other}"),
            }
        }
    };
    assert_eq!(status(public_url.clone()).await, 101);
    assert_eq!(status(origin(&daemon, "other.localhost")).await, 403);
}
