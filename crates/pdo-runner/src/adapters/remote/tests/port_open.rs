//! The opening of a port stream on a link that drops its frames: the first
//! one waits its full delay, the next ones a short one until the Runner
//! speaks again.

use std::time::{Duration, Instant};

use super::fake::*;
use crate::adapters::remote::RemoteTimeouts;
use crate::application::registry::PortRefused;
use crate::domain::contract::{FromRunner, RunnerEvent, Sequenced, PORT_STREAM_REVISION};

const RUN: &str = "20261217-000001-abc0001";

/// How long an opening took, and the reason of its refusal.
async fn refused(w: &World) -> (Duration, String) {
    let start = Instant::now();
    match w.registry.open_port(RUN, 5150).await {
        Some(Err(PortRefused::Disconnected { reason, .. })) => (start.elapsed(), reason),
        Some(Err(other)) => panic!("refused otherwise: {other}"),
        Some(Ok(_)) => panic!("opened"),
        None => panic!("not on a provided Runner"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_link_that_drops_its_frames_is_told_quickly_after_a_first_silence() {
    let w = world_timed(RemoteTimeouts {
        port_open: Duration::from_millis(800),
        port_open_silent: Duration::from_millis(100),
        ..RemoteTimeouts::default()
    });
    *w.end.revision.lock().unwrap() = PORT_STREAM_REVISION;
    assigned(&w, RUN);
    assert!(matches!(w.registry.open_port(RUN, 5150).await, Some(Ok(_))));

    *w.end.drops.lock().unwrap() = true;
    let (first, reason) = refused(&w).await;
    assert!(first >= Duration::from_millis(800), "{first:?}");
    assert_eq!(reason, "it did not answer within 800 ms");

    let (next, reason) = refused(&w).await;
    assert!(next < Duration::from_millis(400), "{next:?}");
    assert_eq!(
        reason,
        "it did not answer within 100 ms, nor the opening before"
    );

    // It speaks again: the next opening waits on it in full, and opens.
    *w.end.drops.lock().unwrap() = false;
    w.end.send_from_runner(FromRunner::Event(Sequenced {
        seq: 0,
        event: RunnerEvent::Heartbeat,
    }));
    assert!(matches!(w.registry.open_port(RUN, 5150).await, Some(Ok(_))));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_frame_during_the_wait_keeps_the_next_wait_full() {
    let w = world_timed(RemoteTimeouts {
        port_open: Duration::from_millis(800),
        port_open_silent: Duration::from_millis(100),
        ..RemoteTimeouts::default()
    });
    *w.end.revision.lock().unwrap() = PORT_STREAM_REVISION;
    assigned(&w, RUN);
    assert!(matches!(w.registry.open_port(RUN, 5150).await, Some(Ok(_))));

    // Only the reply is lost: the Runner's heartbeat still comes meanwhile.
    *w.end.drops.lock().unwrap() = true;
    let end = w.end.clone();
    let beat = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        end.send_from_runner(FromRunner::Event(Sequenced {
            seq: 0,
            event: RunnerEvent::Heartbeat,
        }));
    });
    let (_, reason) = refused(&w).await;
    beat.await.unwrap();
    assert_eq!(reason, "it did not answer within 800 ms");

    let (next, reason) = refused(&w).await;
    assert!(next >= Duration::from_millis(800), "{next:?}");
    assert_eq!(reason, "it did not answer within 800 ms");
}
