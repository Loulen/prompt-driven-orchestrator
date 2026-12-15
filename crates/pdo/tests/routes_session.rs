//! Layer 4 (ADR-0080) — the session routes that are gone: the library
//! assistant (CORE-536) has no route left, and its former addresses answer 404,
//! never the SPA's page, whatever the method.

use std::path::Path;

use crate::common::TestDaemon;

fn seed(_repo: &Path) -> anyhow::Result<()> {
    Ok(())
}

#[tokio::test]
async fn the_library_assistant_routes_are_gone() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let client = reqwest::Client::new();
    for (method, path) in [
        (reqwest::Method::GET, "/sessions/libassist/focus"),
        (reqwest::Method::PUT, "/sessions/libassist/focus"),
        (reqwest::Method::POST, "/sessions/libassist"),
        (reqwest::Method::DELETE, "/sessions/libassist"),
        (reqwest::Method::POST, "/sessions/libassist/save"),
        (reqwest::Method::GET, "/sessions/libassist/draft"),
    ] {
        let resp = client
            .request(method.clone(), format!("{}{path}", daemon.url()))
            .json(&serde_json::json!({ "pipeline_id": "solo" }))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 404, "{method} {path}");
    }
    // The page still answers the front's own addresses.
    let page = client.get(daemon.url()).send().await.unwrap();
    assert_eq!(page.status(), 200);
}
