//! `GET /triggers/{id}/fires?outcome=…` (CORE-415): the history keeps only the
//! outcomes asked for; none asked, or an empty list, keeps every one; an
//! unknown outcome is a `400` naming the admitted ones.

use serde_json::{json, Value};

use crate::common::flow::{post_json, seed_solo};
use crate::common::TestDaemon;

fn seed(repo: &std::path::Path) -> anyhow::Result<()> {
    seed_solo(repo, &[("solo", false)])
}

fn outcomes(fires: &Value) -> Vec<String> {
    fires
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["outcome"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn the_fires_route_filters_on_the_outcomes_asked_for() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let (status, trigger) = post_json(
        &daemon,
        "/triggers",
        json!({
            "name": "filtered",
            "pipeline_id": "solo",
            "cron": "0 3 * * *",
            "input_template": "go",
            "target_repo": daemon.target_repo(),
        }),
    )
    .await;
    assert_eq!(status, 201, "{trigger}");
    let id = trigger["id"].as_str().unwrap().to_string();
    // The first Run now fires; the second finds it still running and skips.
    for _ in 0..2 {
        let (status, body) = post_json(&daemon, &format!("/triggers/{id}/fire"), json!({})).await;
        assert!((200..300).contains(&status), "{status}: {body}");
    }

    let all = outcomes(&daemon.get_json(&format!("/triggers/{id}/fires")).await);
    assert_eq!(all, ["skipped-overlap", "fired"], "newest first");
    for unfiltered in ["?outcome=", "?outcome=,"] {
        let fires = daemon
            .get_json(&format!("/triggers/{id}/fires{unfiltered}"))
            .await;
        assert_eq!(outcomes(&fires), all, "{unfiltered}");
    }
    let fired = daemon
        .get_json(&format!("/triggers/{id}/fires?outcome=fired"))
        .await;
    assert_eq!(outcomes(&fired), ["fired"]);
    let both = daemon
        .get_json(&format!(
            "/triggers/{id}/fires?outcome=fired,skipped-overlap"
        ))
        .await;
    assert_eq!(outcomes(&both), all);
    let none = daemon
        .get_json(&format!("/triggers/{id}/fires?outcome=guard-error,error"))
        .await;
    assert_eq!(outcomes(&none), Vec::<String>::new());

    let refused = reqwest::get(format!(
        "{}/triggers/{id}/fires?outcome=fired,nope",
        daemon.url()
    ))
    .await
    .unwrap();
    assert_eq!(refused.status(), 400);
    let body = refused.text().await.unwrap();
    for admitted in [
        "nope",
        "fired",
        "skipped-overlap",
        "skipped-suspended",
        "guard-exit-nonzero",
        "guard-error",
        "error",
        "refused",
    ] {
        assert!(body.contains(admitted), "{admitted} in {body}");
    }
}
