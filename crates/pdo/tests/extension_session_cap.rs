//! `Host::session_cap`: an extension reads the instance's effective session
//! cap, on a real daemon serving the test extension, the value the admission
//! applies: the stored setting, else `PDO_SESSION_CAP`, else the default. A
//! changed setting is read at the next call, without a restart.

use pdo::extension_api::Extension;
use serde_json::{json, Value};

use crate::common::{lock_session_cap, lock_session_cap_unset, TestDaemon};
use crate::test_extension::{Refusal, TestExtension};

async fn daemon() -> TestDaemon {
    let (ext, _control) = TestExtension::new(Refusal::Nothing);
    let extensions: Vec<Box<dyn Extension>> = vec![Box::new(ext)];
    TestDaemon::spawn_with_extensions(|_| Ok(()), extensions)
        .await
        .unwrap()
}

async fn read(daemon: &TestDaemon) -> Value {
    let body: Value = reqwest::get(format!("{}/ext/test/session-cap", daemon.url()))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    body["session_cap"].clone()
}

async fn set_session_cap(daemon: &TestDaemon, cap: Value) {
    let response = reqwest::Client::new()
        .put(format!("{}/settings", daemon.url()))
        .json(&json!({ "session_cap": cap }))
        .send()
        .await
        .unwrap();
    assert!(response.status().is_success(), "{}", response.status());
}

#[tokio::test]
async fn an_extension_reads_the_stored_session_cap_fresh_at_each_call() {
    let _env = lock_session_cap_unset();
    let daemon = daemon().await;
    let default = pdo_run::domain::admission::DEFAULT_SESSION_CAP;
    assert_eq!(read(&daemon).await, json!(default));

    set_session_cap(&daemon, json!(3)).await;
    assert_eq!(read(&daemon).await, json!(3));

    set_session_cap(&daemon, json!(1)).await;
    assert_eq!(read(&daemon).await, json!(1));
}

#[tokio::test]
async fn without_a_stored_cap_the_environment_answers() {
    let _env = lock_session_cap("5");
    let daemon = daemon().await;
    assert_eq!(read(&daemon).await, json!(5));

    // The stored setting wins over the environment, as in the admission.
    set_session_cap(&daemon, json!(2)).await;
    assert_eq!(read(&daemon).await, json!(2));
}
