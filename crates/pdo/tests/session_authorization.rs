//! The session context's mutations go through the Autorisation d'opération
//! (#920): an extension that refuses them turns each gesture into a `403` with
//! its reason, and the reads stay open.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use pdo::extension_api::{Actor, Authorization, Extension, Manifest, Operation, ResourceKind};
use pdo::DaemonConfig;
use pdo::{serve, Config};

/// Refuses every Operation on a session or a node, and records what it saw.
struct NoSessions(Arc<Mutex<Vec<Operation>>>);

impl Extension for NoSessions {
    fn manifest(&self) -> Manifest {
        Manifest::new("no-sessions", "No sessions", "0.0.0")
    }

    fn authorize(&self, _actor: &Actor, operation: &Operation) -> Authorization {
        self.0.lock().unwrap().push(operation.clone());
        match operation.resource {
            ResourceKind::Session | ResourceKind::Node | ResourceKind::Pipeline => {
                Authorization::deny("sessions are closed today")
            }
            _ => Authorization::Allow,
        }
    }
}

#[tokio::test]
async fn a_refusing_extension_turns_every_session_gesture_into_a_named_403() {
    let repo = tempfile::tempdir().unwrap();
    let seen: Arc<Mutex<Vec<Operation>>> = Arc::default();
    let daemon = serve(
        Config::new(SocketAddr::from(([127, 0, 0, 1], 0)), repo.path()).with_daemon_config(
            DaemonConfig {
                // The extensions' data folders stay out of the real `$HOME`.
                sandbox_home_override: Some(repo.path().join("home")),
                tmux_cmd_override: Some("exec sleep 600".to_string()),
                run_update_check_loop: false,
                run_trigger_scheduler_loop: false,
                price_refresh_at_boot: false,
                nested_daemon: true,
                ..DaemonConfig::default()
            },
        ),
        vec![Box::new(NoSessions(seen.clone()))],
    )
    .await
    .unwrap();
    let base = format!("http://{}", daemon.addr());
    let client = reqwest::Client::new();
    let refused = serde_json::json!({
        "error": "operation_refused",
        "message": "operation refused: sessions are closed today",
        "reason": "sessions are closed today",
        "sentence": "You don't have the rights to do this.",
    });

    let open = client
        .post(format!("{base}/sessions/support"))
        .json(&serde_json::json!({
            "choice": { "mode": "custom", "harness": "claude" },
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(open.status(), 403);
    assert_eq!(open.json::<serde_json::Value>().await.unwrap(), refused);

    let shell = client
        .post(format!("{base}/sessions/20260101-000000-abcdef0/shell"))
        .send()
        .await
        .unwrap();
    assert_eq!(shell.status(), 403);
    assert_eq!(shell.json::<serde_json::Value>().await.unwrap(), refused);

    let wait = client
        .post(format!(
            "{base}/runs/20260101-000000-abcdef0/nodes/worker/wait-user"
        ))
        .json(&serde_json::json!({ "iter": 1 }))
        .send()
        .await
        .unwrap();
    assert_eq!(wait.status(), 403);

    let close = client
        .delete(format!("{base}/sessions/support"))
        .send()
        .await
        .unwrap();
    assert_eq!(close.status(), 403);

    // The reads are not Operations: they stay open.
    let status = client.get(format!("{base}/sessions")).send().await.unwrap();
    assert_eq!(status.status(), 200);
    let support = client
        .get(format!("{base}/sessions/support"))
        .send()
        .await
        .unwrap();
    assert_eq!(support.status(), 200);
    assert_eq!(
        support.json::<serde_json::Value>().await.unwrap()["alive"],
        false,
        "the refused agent was never opened"
    );

    let asked = seen.lock().unwrap().clone();
    assert!(
        asked.iter().any(|o| o.resource == ResourceKind::Session),
        "{asked:?}"
    );
    assert!(
        asked.iter().any(|o| o.resource == ResourceKind::Node),
        "{asked:?}"
    );
}
