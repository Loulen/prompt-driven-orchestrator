//! The entry to a mount de port (`EnterPortMount`) over in-memory ports: a
//! Droit withdrawn after the entry cuts the session at its next judgment, a
//! re-entry with a live cookie keeps it, and the archive of the mount's Run
//! forgets its sessions.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pdo_kernel::extension_host::ExtensionHost;
use pdo_kernel::{Actor, ResourceKind, Verb};
use pdo_platform::application::enter_port_mount::{EnterPortMount, MountSessions};
use pdo_platform::application::page_journal::PageMountLock;
use pdo_platform::application::ports::{BoxFuture, PublicUrlSetting};
use pdo_platform::application::release_run_pages::ReleaseRunPages;
use pdo_platform::domain::page_mount::{PageMount, PageSource};

use crate::fakes::{Files, Host, Pages};

struct Https;

impl PublicUrlSetting for Https {
    fn resolve(&self) -> BoxFuture<'_, String> {
        Box::pin(async { "https://pdo.example.test".to_string() })
    }
    fn pages_domain(&self) -> BoxFuture<'_, Option<String>> {
        Box::pin(async { Some("pages.example.test".to_string()) })
    }
}

fn port_mount() -> PageMount {
    PageMount {
        name: "demo".into(),
        source: PageSource::Port { port: 5150 },
        run_id: Some("r1".into()),
        node_id: None,
        created_at: "t1".into(),
        guide: None,
        owner: None,
        project_id: Some("p1".into()),
    }
}

struct World {
    pages: Arc<Pages>,
    sessions: Arc<MountSessions>,
    allowed: Arc<AtomicBool>,
    entry: EnterPortMount,
}

fn world() -> World {
    let pages = Arc::new(Pages(Mutex::new(BTreeMap::from([(
        "demo".to_string(),
        port_mount(),
    )]))));
    let sessions = Arc::new(MountSessions::default());
    let allowed = Arc::new(AtomicBool::new(true));
    let read = allowed.clone();
    let host = Host::refusing_when(move |_, operation| {
        operation.resource == ResourceKind::PageMount
            && operation.verb == Verb::Read
            && !read.load(Ordering::SeqCst)
    });
    let entry = EnterPortMount::new(
        pages.clone(),
        Arc::new(Https),
        host as Arc<dyn ExtensionHost>,
        sessions.clone(),
    )
    .trusting_rights_for(Duration::ZERO);
    World {
        pages,
        sessions,
        allowed,
        entry,
    }
}

/// The ticket of the entry link `open` answered.
fn ticket_of(location: &str) -> String {
    let query = location.split_once("ticket=").unwrap().1;
    query.split('&').next().unwrap().to_string()
}

/// Enter `demo` as the local operator: the cookie's value.
async fn enter(w: &World) -> String {
    let mount = port_mount();
    let location = w
        .entry
        .open(&Actor::LocalOperator, &mount, Some("/a"))
        .await
        .unwrap();
    assert!(
        location.starts_with("https://demo.pages.example.test/__pdo/enter?ticket="),
        "{location}"
    );
    let entered = w
        .entry
        .enter(&mount, &ticket_of(&location), &[])
        .await
        .unwrap();
    assert_eq!(entered.to, "/a");
    let set = entered.set_cookie.unwrap();
    assert!(set.ends_with("; Secure"), "{set}");
    set.split(';')
        .next()
        .unwrap()
        .split_once('=')
        .unwrap()
        .1
        .to_string()
}

#[tokio::test]
async fn a_droit_withdrawn_after_the_entry_cuts_the_session_at_its_next_judgment() {
    let w = world();
    let cookie = enter(&w).await;
    assert!(w.entry.admits(&port_mount(), &cookie));
    w.allowed.store(false, Ordering::SeqCst);
    assert!(!w.entry.admits(&port_mount(), &cookie));
    w.allowed.store(true, Ordering::SeqCst);
    assert!(
        !w.entry.admits(&port_mount(), &cookie),
        "the refused session ended"
    );
}

#[tokio::test]
async fn entering_again_with_a_live_cookie_keeps_it_and_a_planted_one_is_skipped() {
    let w = world();
    let cookie = enter(&w).await;
    let mount = port_mount();
    let location = w
        .entry
        .open(&Actor::LocalOperator, &mount, None)
        .await
        .unwrap();
    let again = w
        .entry
        .enter(&mount, &ticket_of(&location), &["planted", &cookie])
        .await
        .unwrap();
    assert_eq!(again.set_cookie, None);
    assert_eq!(again.to, "/");
    assert_eq!(
        w.entry.admitted(&mount, &["planted", &cookie]),
        Some(cookie)
    );
}

#[tokio::test]
async fn the_archive_of_the_run_forgets_its_mount_s_sessions() {
    let w = world();
    let cookie = enter(&w).await;
    let release = ReleaseRunPages::new(
        w.pages.clone(),
        Arc::new(Files::default()),
        PageMountLock::default(),
        w.sessions.clone(),
    );
    assert_eq!(release.execute("r1").await.unwrap(), 1);
    assert!(!w.entry.admits(&port_mount(), &cookie));
}
