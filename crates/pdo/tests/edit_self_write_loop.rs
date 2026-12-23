//! Layer 3a — proves Bug E (#17) is fixed: the daemon's `pipeline_watcher` no
//! longer broadcasts `pipeline_changed` for writes the daemon performed itself
//! (PUT /pipelines/:id), but still broadcasts for external writes.

use std::time::Duration;

use crate::common::{ws_text, TestDaemon};
use futures_util::{SinkExt, StreamExt};
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::protocol::Message;

const PIPELINE_NAME: &str = "editable";
const INITIAL_YAML: &str = r#"name: editable
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: worker
    name: worker
    type: agent
    isolated_worktree: false
    inputs:
      - name: task
    outputs:
      - name: result
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: worker, port: task }
"#;

const UPDATED_YAML: &str = r#"name: editable
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: worker
    name: worker
    type: agent
    isolated_worktree: false
    inputs:
      - name: task
      - name: extra
    outputs:
      - name: result
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: worker, port: task }
"#;

fn seed_pipeline(repo: &std::path::Path) -> anyhow::Result<()> {
    let dir = repo.join(".pdo").join("pipelines");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(format!("{PIPELINE_NAME}.yaml")), INITIAL_YAML)?;
    Ok(())
}

fn pipeline_path(repo: &std::path::Path) -> std::path::PathBuf {
    repo.join(".pdo")
        .join("pipelines")
        .join(format!("{PIPELINE_NAME}.yaml"))
}

/// Read pipeline_changed events for `pipeline_id` until the deadline elapses or
/// the WS closes. Discards `ready` / `heartbeat`. Returns the first match found,
/// or `None` if the deadline hit silence.
async fn next_pipeline_changed_for(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    pipeline_id: &str,
    deadline: Duration,
) -> Option<serde_json::Value> {
    let result = timeout(deadline, async {
        loop {
            let next = ws.next().await?;
            let msg = next.ok()?;
            let Some(text) = ws_text(&msg) else {
                continue;
            };
            let parsed: serde_json::Value = serde_json::from_str(text).ok()?;
            if parsed["type"] == "pipeline_changed" && parsed["pipeline_id"] == pipeline_id {
                return Some(parsed);
            }
        }
    })
    .await;
    result.ok().flatten()
}

#[tokio::test]
async fn put_pipeline_does_not_trigger_self_broadcast() {
    let daemon = TestDaemon::spawn(seed_pipeline).await.unwrap();

    let mut ws = daemon.connect_ws().await.unwrap();
    // drain the initial `ready`
    let _ = ws.next().await.unwrap().unwrap();

    let body = serde_json::json!({ "yaml": UPDATED_YAML, "prompts": {} });
    let resp = reqwest::Client::new()
        .put(format!("{}/pipelines/{}", daemon.url(), PIPELINE_NAME))
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200, "PUT should succeed");

    // Watcher debounce is 1s. 3s of silence proves the suppression worked
    // end-to-end.
    let evt = next_pipeline_changed_for(&mut ws, PIPELINE_NAME, Duration::from_secs(3)).await;
    assert!(
        evt.is_none(),
        "expected no pipeline_changed broadcast for self-write, got {evt:?}"
    );
}

#[tokio::test]
async fn own_write_read_over_and_over_is_not_an_outside_edit() {
    // Opening a file is an event for the watcher, so reads in a row put off the
    // moment it settles, long after the write.
    let daemon = TestDaemon::spawn(seed_pipeline).await.unwrap();

    let mut ws = daemon.connect_ws().await.unwrap();
    let _ = ws.next().await.unwrap().unwrap();

    let url = format!("{}/pipelines/{}", daemon.url(), PIPELINE_NAME);
    let client = reqwest::Client::new();
    let body = serde_json::json!({ "yaml": UPDATED_YAML, "prompts": {} });
    let saved = client.put(&url).json(&body).send().await.unwrap();
    assert_eq!(saved.status(), 200, "PUT should succeed");
    for _ in 0..15 {
        let read = client.get(&url).send().await.unwrap();
        assert_eq!(read.status(), 200);
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    let evt = next_pipeline_changed_for(&mut ws, PIPELINE_NAME, Duration::from_secs(3)).await;
    assert!(
        evt.is_none(),
        "the daemon took its own save for an outside edit: {evt:?}"
    );
}

#[tokio::test]
async fn external_write_still_triggers_broadcast() {
    let daemon = TestDaemon::spawn(seed_pipeline).await.unwrap();

    let mut ws = daemon.connect_ws().await.unwrap();
    let _ = ws.next().await.unwrap().unwrap();

    // Write directly to disk — bypassing the API. This is what vim / git checkout
    // / a future Pipeline Manager looks like to the watcher. The fix must NOT
    // break detection of these.
    std::fs::write(pipeline_path(daemon.repo_root()), UPDATED_YAML).unwrap();

    let evt = next_pipeline_changed_for(&mut ws, PIPELINE_NAME, Duration::from_secs(4))
        .await
        .expect("external write should still emit pipeline_changed within 4s");

    assert_eq!(evt["type"], "pipeline_changed");
    assert_eq!(evt["pipeline_id"], PIPELINE_NAME);
}

#[tokio::test]
async fn read_only_get_does_not_trigger_broadcast() {
    // Bug F: notify-debouncer-mini reports events for plain reads on this
    // platform, which previously fed into a self-perpetuating broadcast loop
    // (broadcast → frontend GETs → watcher fires → broadcast). The mtime
    // dedup filter must catch these.
    let daemon = TestDaemon::spawn(seed_pipeline).await.unwrap();

    let mut ws = daemon.connect_ws().await.unwrap();
    let _ = ws.next().await.unwrap().unwrap();

    // GET the pipeline a few times. Each call invokes std::fs::read_to_string
    // inside the daemon, which the watcher used to amplify into a broadcast.
    for _ in 0..3 {
        reqwest::get(format!("{}/pipelines/{}", daemon.url(), PIPELINE_NAME))
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
    }

    // Generous window: the mini debouncer aggregates over 1s, give it a couple
    // of cycles to be sure nothing arrives.
    let evt = next_pipeline_changed_for(&mut ws, PIPELINE_NAME, Duration::from_secs(3)).await;
    assert!(
        evt.is_none(),
        "GET should not produce pipeline_changed, got {evt:?}"
    );
}

#[tokio::test]
async fn an_outside_edit_after_a_save_is_announced_however_soon() {
    // The daemon knows its own write by the modification time it left, not by
    // its age: an edit made outside right after a save is still an outside one,
    // also when a read keeps the file busy in between.
    let daemon = TestDaemon::spawn(seed_pipeline).await.unwrap();
    let url = format!("{}/pipelines/{}", daemon.url(), PIPELINE_NAME);
    let client = reqwest::Client::new();
    for (read_at, edit_at) in [(None, 500), (Some(500), 1200), (None, 3000)] {
        let mut ws = daemon.connect_ws().await.unwrap();
        let _ = ws.next().await.unwrap().unwrap();
        let body = serde_json::json!({ "yaml": UPDATED_YAML, "prompts": {} });
        let saved = client.put(&url).json(&body).send().await.unwrap();
        assert_eq!(saved.status(), 200, "PUT should succeed");
        let at = tokio::time::Instant::now();
        if let Some(ms) = read_at {
            tokio::time::sleep_until(at + Duration::from_millis(ms)).await;
            let read = client.get(&url).send().await.unwrap();
            assert_eq!(read.status(), 200);
        }
        tokio::time::sleep_until(at + Duration::from_millis(edit_at)).await;
        std::fs::write(pipeline_path(daemon.repo_root()), INITIAL_YAML).unwrap();

        let evt = next_pipeline_changed_for(&mut ws, PIPELINE_NAME, Duration::from_secs(4)).await;
        let evt = evt.unwrap_or_else(|| {
            panic!("edited outside {edit_at} ms after a save, read at {read_at:?}: no word of it")
        });
        assert_eq!(evt["outside"], true, "{evt}");
        // Force-close the socket so the daemon's WS handler exits cleanly.
        let _ = ws.send(Message::Close(None)).await;
    }
}
