//! A damaged row of `pdo.db` costs its own Run at most: the daemon starts on
//! it, coming from the version before the indexes on the JSON of the events
//! and of the Résumés, and serves the other Runs.

use serde_json::json;

use crate::common::flow::{
    git_init, post_json, solo_pipeline_yaml, wait_run_status, write_pipeline,
};
use crate::common::TestDaemon;
use crate::extension_merge_state::launch;

/// A completed Run in the repository `root`, which the daemon was started at.
async fn completed_in(daemon: &TestDaemon, root: &std::path::Path) -> String {
    let run_id = launch(daemon, json!({ "target_repo": root })).await;
    let out = root
        .join(".pdo/runs")
        .join(&run_id)
        .join("worktree/.pdo/artifacts/worker/iter-1/out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("output.md"), "artifact\n").unwrap();
    let (code, body) = post_json(
        daemon,
        &format!("/runs/{run_id}/nodes/worker/done"),
        json!({ "iter": 1 }),
    )
    .await;
    assert_eq!(code, 200, "{body}");
    wait_run_status(daemon, &run_id, "completed").await;
    run_id
}

#[tokio::test]
async fn the_daemon_starts_on_a_damaged_row_and_serves_the_other_runs() {
    let root = tempfile::tempdir().unwrap();
    write_pipeline(root.path(), "solo", &solo_pipeline_yaml("solo", false)).unwrap();
    git_init(root.path()).unwrap();

    let first = TestDaemon::spawn_at(root.path()).await.unwrap();
    let whole = completed_in(&first, root.path()).await;
    let no_summary = completed_in(&first, root.path()).await;
    let no_start = completed_in(&first, root.path()).await;
    drop(first);

    let path = root.path().join(".pdo/pdo.db");
    let db = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    // What the version before leaves: neither index.
    for index in ["idx_run_summaries_status", "idx_events_parent_run"] {
        sqlx::query(&format!("DROP INDEX IF EXISTS {index}"))
            .execute(&db)
            .await
            .unwrap();
    }
    for (damage, run_id) in [
        (
            "UPDATE run_summaries SET summary = '{\"run_id\": tru' WHERE run_id = ?",
            &no_summary,
        ),
        (
            "UPDATE events SET payload = '{\"pipeline_name\": tru' \
             WHERE kind = 'run_started' AND run_id = ?",
            &no_start,
        ),
    ] {
        let damaged = sqlx::query(damage).bind(run_id).execute(&db).await.unwrap();
        assert_eq!(damaged.rows_affected(), 1, "{damage}");
    }
    db.close().await;

    let second = TestDaemon::spawn_at(root.path())
        .await
        .expect("a damaged row must not keep the daemon from starting");
    let listed = second.get_json("/runs").await;
    let status = |run_id: &str| {
        listed
            .as_array()
            .unwrap()
            .iter()
            .find(|run| run["run_id"] == run_id)
            .map(|run| run["status"].clone())
    };
    assert_eq!(status(&whole), Some(json!("completed")), "{listed:#}");
    // Its log is whole: its Résumé is written again from it.
    assert_eq!(status(&no_summary), Some(json!("completed")), "{listed:#}");
    for run_id in [&whole, &no_summary] {
        let run = second.get_json(&format!("/runs/{run_id}")).await;
        assert_eq!(run["status"], "completed", "{run:#}");
        assert_eq!(run["pipeline_name"], "solo", "{run:#}");
    }
    // A Run launched next to the damaged ones goes to its end.
    let next = completed_in(&second, root.path()).await;
    for run_id in [&whole, &no_summary, &no_start, &next] {
        let _ = std::fs::remove_dir_all(second.durable_run_dir(run_id));
    }
}
