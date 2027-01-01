//! The *Ménage de fin de Run* (ADR-0136) of a Run launched again as it ends:
//! what works for it now is not what it left.

use std::sync::Arc;
use std::time::{Duration, Instant};

use pdo_run::application::end_of_run::tidy_on_terminal;
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::RunStatus;
use pdo_runner::adapters::embedded::{testing::registry_over, EmbeddedOptions};
use pdo_session::domain::names::node_session_name;

use crate::affectation_actor::RUN;
use crate::fakes::*;

#[tokio::test]
async fn the_end_of_a_run_reopened_since_stops_nothing_of_it() {
    let tmux = Arc::new(FakeTmux::default());
    let w = world_on(registry_over(tmux.clone(), EmbeddedOptions::default()));
    seed_relay(&w, RUN).await;
    let halted = event(RUN, EventKind::RunHalted, None);
    let mut reopened = event(RUN, EventKind::CommandIssued, None);
    reopened.payload = Some(serde_json::json!({ "command": "reopen_run" }));
    for event in [&halted, &reopened] {
        w.runs.append_event().execute(event).await.unwrap();
    }
    assert_eq!(state(&w, RUN).status, RunStatus::Running);
    let session = node_session_name(RUN, "worker", 2);
    tmux.live.lock().unwrap().insert(session.clone());
    let works = || tmux.live.lock().unwrap().contains(&session);

    tidy_on_terminal(&w.runs, RUN).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(works(), "the Run lives again");

    w.runs.append_event().execute(&halted).await.unwrap();
    tidy_on_terminal(&w.runs, RUN).await;
    let deadline = Instant::now() + Duration::from_secs(10);
    while works() {
        assert!(Instant::now() < deadline, "the Run ended for good");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}
