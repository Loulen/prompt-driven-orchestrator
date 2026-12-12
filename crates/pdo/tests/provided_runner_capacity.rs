//! The Capacité a provider of Runners gives (`RunnerProvider::capacity`):
//! `GET /sessions` relays it as `capacity`, absent without a provider or
//! when it says nothing (or panics), `live` and `cap` unchanged; its
//! `Host::runner_capacity_changed` is announced on `/ws`.

use std::time::{Duration, Instant};

use futures_util::StreamExt;
use serde_json::{json, Value};

use crate::common::flow::seed_solo;
use crate::common::TestDaemon;
use crate::test_extension::runners::Capacity;
use crate::test_extension::{Refusal, TestExtension};
use pdo::extension_api::{RunnerCapacity, RunnerCapacityLine, RunnerCapacityTone};

fn seed(repo: &std::path::Path) -> anyhow::Result<()> {
    seed_solo(repo, &[("solo", false)])
}

fn two_runners() -> RunnerCapacity {
    RunnerCapacity::new(2, 5)
        .with_link("#/ext/test/settings/page")
        .with_runner(RunnerCapacityLine::new(
            "r1",
            "Connected",
            RunnerCapacityTone::Done,
            2,
            Some(3),
        ))
        .with_runner(RunnerCapacityLine::new(
            "r2",
            "Connected",
            RunnerCapacityTone::Done,
            0,
            Some(2),
        ))
}

#[tokio::test]
async fn without_a_provider_the_sessions_carry_no_capacity() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let gauge = daemon.get_json("/sessions").await;
    assert!(gauge.get("capacity").is_none(), "{gauge}");
    assert!(
        gauge["live"].is_number() && gauge["cap"].is_number(),
        "{gauge}"
    );
}

#[tokio::test]
async fn the_capacity_a_provider_gives_is_relayed_as_is() {
    let (ext, control) = TestExtension::new(Refusal::Nothing);
    let daemon = TestDaemon::spawn_with_extensions(seed, ext.boxed())
        .await
        .unwrap();
    let before = daemon.get_json("/sessions").await;
    assert!(
        before.get("capacity").is_none(),
        "a provider saying nothing: {before}"
    );

    control.runners.give_capacity(Capacity::Gives(
        two_runners().with_waiting(1, Some("only r1 can carry them".into())),
    ));
    let gauge = daemon.get_json("/sessions").await;
    assert_eq!(
        gauge["capacity"],
        json!({
            "busy": 2, "places": 5, "waiting": 1, "lost": 0,
            "link": "#/ext/test/settings/page",
            "waiting_note": "only r1 can carry them",
            "runners": [
                { "name": "r1", "state": "Connected", "tone": "done", "busy": 2, "places": 3 },
                { "name": "r2", "state": "Connected", "tone": "done", "busy": 0, "places": 2 },
            ],
        }),
        "{gauge}"
    );
    assert_eq!(
        (&gauge["live"], &gauge["cap"]),
        (&before["live"], &before["cap"]),
        "the sessions of the daemon's machine are unchanged"
    );
}

#[tokio::test]
async fn a_provider_that_panics_gives_no_capacity() {
    let (ext, control) = TestExtension::new(Refusal::Nothing);
    let daemon = TestDaemon::spawn_with_extensions(seed, ext.boxed())
        .await
        .unwrap();
    control.runners.give_capacity(Capacity::Panics);
    let gauge = daemon.get_json("/sessions").await;
    assert!(gauge.get("capacity").is_none(), "{gauge}");
    assert!(gauge["live"].is_number(), "{gauge}");
    // The provider recovers: the next capacity it gives shows.
    control
        .runners
        .give_capacity(Capacity::Gives(two_runners()));
    let gauge = daemon.get_json("/sessions").await;
    assert_eq!(gauge["capacity"]["places"], 5, "{gauge}");
}

#[tokio::test]
async fn a_change_of_the_capacity_is_announced_on_the_live_stream() {
    let (ext, control) = TestExtension::new(Refusal::Nothing);
    let daemon = TestDaemon::spawn_with_extensions(seed, ext.boxed())
        .await
        .unwrap();
    let mut ws = daemon.connect_ws().await.unwrap();
    // Subscribed once the stream greets.
    frame_of_type(&mut ws, "ready").await;
    control
        .runners
        .give_capacity(Capacity::Gives(two_runners()));
    frame_of_type(&mut ws, "runner_capacity_changed").await;
}

/// Read `/ws` until a frame of type `kind` (10 s budget).
async fn frame_of_type<S>(ws: &mut S, kind: &str)
where
    S: futures_util::Stream<
            Item = Result<
                tokio_tungstenite::tungstenite::Message,
                tokio_tungstenite::tungstenite::Error,
            >,
        > + Unpin,
{
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(Instant::now() < deadline, "no `{kind}` on /ws");
        let Ok(Some(Ok(msg))) = tokio::time::timeout(Duration::from_millis(300), ws.next()).await
        else {
            continue;
        };
        let frame: Value = msg
            .to_text()
            .ok()
            .and_then(|t| serde_json::from_str(t).ok())
            .unwrap_or(Value::Null);
        if frame["type"] == kind {
            return;
        }
    }
}
