//! The session cap bounds the daemon's machine (CORE-527): with the cap at 1,
//! a node of a Run on the test extension's provided Runner and a node of a Run
//! on the embedded Runner both start, and only the embedded one takes the
//! slot; a second embedded node waits.

use serde_json::json;

use crate::provided_runner::{agent_fixture, create_run, run_state, wait_node};
use crate::test_extension::runners::{Answer, RUNNER};

#[tokio::test]
async fn a_node_on_a_provided_runner_takes_no_slot_of_the_cap() {
    let f = agent_fixture("exec sleep 600").await;
    let resp = reqwest::Client::new()
        .put(format!("{}/settings", f.daemon.url()))
        .json(&json!({ "session_cap": 1 }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200, "PUT /settings session_cap=1");

    // On the provided Runner: it runs, and takes no slot.
    let remote = create_run(&f.daemon).await;
    wait_node(&f.daemon, &remote, "w", "running").await;
    assert_eq!(run_state(&f.daemon, &remote).await["runner"], RUNNER);
    let gauge = f.daemon.get_json("/sessions").await;
    assert_eq!(
        (gauge["live"].clone(), gauge["cap"].clone()),
        (json!(0), json!(1)),
        "{gauge}"
    );

    // On the embedded Runner: it runs too, and fills the cap.
    f.control.runners.answer(Answer::Embedded);
    let embedded = create_run(&f.daemon).await;
    wait_node(&f.daemon, &embedded, "w", "running").await;
    assert!(run_state(&f.daemon, &embedded).await["runner"].is_null());
    let gauge = f.daemon.get_json("/sessions").await;
    assert_eq!(gauge["live"], 1, "{gauge}");

    // A second embedded node finds the cap full: it waits.
    let third = create_run(&f.daemon).await;
    wait_node(&f.daemon, &third, "w", "waiting").await;
    // The remote one still runs, untouched.
    assert_eq!(
        run_state(&f.daemon, &remote).await["nodes"]["w"]["status"],
        "running"
    );
}
