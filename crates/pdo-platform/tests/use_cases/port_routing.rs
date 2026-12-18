//! The routing of a mount de port: at most so many connections to one mount
//! at once, each giving its place back once dropped.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use pdo_platform::application::ports::*;
use pdo_platform::application::route_port_mount::{RoutePortMount, MAX_CONNECTIONS_PER_MOUNT};
use pdo_platform::domain::page_mount::{PageMount, PageSource};
use pdo_platform::domain::port_proxy::DialCause;

use crate::fakes::Pages;

struct Domain;

impl PublicUrlSetting for Domain {
    fn resolve(&self) -> BoxFuture<'_, String> {
        Box::pin(async { "http://localhost:7000".to_string() })
    }
    fn pages_domain(&self) -> BoxFuture<'_, Option<String>> {
        Box::pin(async { Some("pages.localhost".to_string()) })
    }
}

/// Every connection a pipe of its own; how many were dialed.
#[derive(Default)]
struct Dialer(AtomicUsize);

impl PortDialer for Dialer {
    fn dial<'a>(
        &'a self,
        _mount: &'a PageMount,
        _port: u16,
    ) -> BoxFuture<'a, Result<Box<dyn PortStream>, DialError>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Box::pin(async {
            let (ours, _theirs) = tokio::io::duplex(8);
            Ok(Box::new(ours) as Box<dyn PortStream>)
        })
    }
}

fn mount(name: &str) -> PageMount {
    PageMount {
        name: name.into(),
        source: PageSource::Port { port: 5150 },
        run_id: None,
        node_id: None,
        created_at: "2026-12-17T00:00:00Z".into(),
        guide: None,
        owner: None,
        project_id: None,
    }
}

#[tokio::test(start_paused = true)]
async fn a_mount_carries_so_many_connections_at_once_and_the_next_waits_then_is_refused() {
    let dialer = Arc::new(Dialer::default());
    let route = RoutePortMount::new(Arc::new(Pages::default()), Arc::new(Domain), dialer.clone());
    let app = mount("app");
    let mut open = Vec::new();
    for _ in 0..MAX_CONNECTIONS_PER_MOUNT {
        open.push(route.dial(&app, 5150).await.expect("within the bound"));
    }
    // Another mount has its own bound.
    assert!(route.dial(&mount("other"), 5150).await.is_ok());

    let refused = match route.dial(&app, 5150).await {
        Err(refused) => refused,
        Ok(_) => panic!("one past the bound"),
    };
    assert_eq!(refused.cause, DialCause::Busy);
    assert_eq!(
        dialer.0.load(Ordering::SeqCst),
        MAX_CONNECTIONS_PER_MOUNT + 1,
        "the one refused never reached the app"
    );

    // One ends while the next waits: the next takes its place.
    let first = open.remove(0);
    let waiting = route.dial(&app, 5150);
    let release = async {
        tokio::time::sleep(Duration::from_secs(1)).await;
        drop(first);
    };
    let (next, ()) = tokio::join!(waiting, release);
    assert!(next.is_ok());
}
