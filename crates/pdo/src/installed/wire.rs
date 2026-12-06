//! The daemon's conversations with an extension's process, and the lookup of
//! its executable: what `supervisor.rs` and `gestures.rs` share.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use axum::body::Body;
use pdo_extension_api::channel::{
    Handshake, StartRequest, HANDSHAKE_PATH, SECRET_HEADER, START_PATH,
};
use tokio::sync::oneshot;

use super::channel::{self, Process};
use super::refusal::{Refusal, EXECUTABLE_NAME};
use super::supervisor::Target;

/// How long one question to a silent process waits before the process is looked at again.
const SLICE: Duration = Duration::from_millis(500);

/// How long an executable has to answer its handshake.
pub(super) const HANDSHAKE_DEADLINE: Duration = Duration::from_secs(15);

/// The folder and the executable `path` names: a folder holding
/// [`EXECUTABLE_NAME`], or an executable file (its folder is then its parent).
pub(super) fn locate(path: &Path) -> Result<(PathBuf, String), Refusal> {
    let shown = path.display().to_string();
    let meta = std::fs::metadata(path).map_err(|_| Refusal::NotFound(shown.clone()))?;
    if meta.is_dir() {
        if path.join(EXECUTABLE_NAME).is_file() {
            Ok((path.to_path_buf(), EXECUTABLE_NAME.to_string()))
        } else {
            Err(Refusal::NoExecutable(shown))
        }
    } else {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .ok_or_else(|| Refusal::NotFound(shown.clone()))?;
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        Ok((parent, name))
    }
}

/// Ask `GET /_pdo/handshake` until the process answers, it exits, or
/// `deadline` passes. A process that accepts the connection and never answers
/// is cut off by the deadline too.
pub(super) async fn handshake(
    target: &Target,
    process: &mut Process,
    deadline: Duration,
) -> Result<Handshake, String> {
    let limit = Instant::now() + deadline;
    let silent = || {
        format!(
            "it did not answer within {} ms",
            deadline.as_millis().max(1)
        )
    };
    loop {
        if let Some(status) = process.exited() {
            return Err(format!("the executable exited ({status}) before answering"));
        }
        // Short slices, so a process that dies while it is being asked is seen.
        let remaining = limit.saturating_duration_since(Instant::now());
        let attempt = tokio::time::timeout(remaining.min(SLICE), ask(target)).await;
        match attempt {
            Err(_) if Instant::now() < limit => {}
            Err(_) => return Err(silent()),
            Ok(Ok(handshake)) => return Ok(handshake),
            // Not listening yet: try again until the deadline.
            Ok(Err(Asked::NotYet(_))) if Instant::now() < limit => {
                tokio::time::sleep(Duration::from_millis(40)).await
            }
            Ok(Err(Asked::NotYet(why))) => {
                let why = format!("{}: {why}", silent());
                return Err(explain_exit(process, "before answering", why).await);
            }
            Ok(Err(Asked::Refused(why))) => {
                return Err(explain_exit(process, "before answering", why).await)
            }
        }
    }
}

/// `why`, unless the process ended meanwhile: a process that dies while it is
/// being asked shows as a dropped connection, and the useful news is that it
/// exited. The exit may take a moment to be seen.
async fn explain_exit(process: &mut Process, when: &str, why: String) -> String {
    for _ in 0..5 {
        if let Some(status) = process.exited() {
            return format!("the executable exited ({status}) {when}");
        }
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
    why
}

enum Asked {
    /// The connection could not be made: the process is not listening yet.
    NotYet(String),
    /// It answered, wrongly.
    Refused(String),
}

async fn ask(target: &Target) -> Result<Handshake, Asked> {
    use http_body_util::BodyExt;
    let request = hyper::Request::builder()
        .uri(HANDSHAKE_PATH)
        .header(SECRET_HEADER, &target.secret)
        .body(Body::empty())
        .map_err(|e| Asked::Refused(e.to_string()))?;
    let response = channel::send(&target.socket, request)
        .await
        .map_err(|e| Asked::NotYet(format!("{e:#}")))?;
    if !response.status().is_success() {
        return Err(Asked::Refused(format!(
            "it answered {} to the handshake",
            response.status()
        )));
    }
    let bytes = response
        .into_body()
        .collect()
        .await
        .map_err(|e| Asked::Refused(e.to_string()))?
        .to_bytes();
    serde_json::from_slice(&bytes).map_err(|e| {
        Asked::Refused(format!(
            "its handshake is not the one this PDO expects: {e}"
        ))
    })
}

/// Tell the extension to start, with its data folder.
pub(super) async fn start(
    target: &Target,
    process: &mut Process,
    data_dir: &Path,
) -> Result<(), Refusal> {
    let body = serde_json::to_vec(&StartRequest {
        data_dir: data_dir.display().to_string(),
    })
    .map_err(|e| Refusal::Handshake(e.to_string()))?;
    let request = hyper::Request::builder()
        .method("POST")
        .uri(START_PATH)
        .header(SECRET_HEADER, &target.secret)
        .header("content-type", "application/json")
        .body(Body::from(body))
        .map_err(|e| Refusal::Handshake(e.to_string()))?;
    let response = match channel::send(&target.socket, request).await {
        Ok(response) => response,
        Err(e) => {
            let why = explain_exit(process, "when told to start", format!("{e:#}")).await;
            return Err(Refusal::Handshake(why));
        }
    };
    if response.status().is_success() {
        Ok(())
    } else {
        Err(Refusal::Handshake(format!(
            "it answered {} when told to start",
            response.status()
        )))
    }
}

/// Ask the task that owns a process to stop it, and wait until it did.
pub(super) async fn stop_process(stop: Option<oneshot::Sender<oneshot::Sender<()>>>) {
    let Some(stop) = stop else { return };
    let (done, wait) = oneshot::channel();
    if stop.send(done).is_ok() {
        let _ = wait.await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::installed::channel::SocketDir;
    use std::os::unix::fs::PermissionsExt;

    /// A process that sleeps and never listens, behind a socket that accepts
    /// connections (the listener is held) but is never answered.
    fn silent_process(dir: &SocketDir, script: &str) -> (Target, Process, tempfile::TempDir) {
        let work = tempfile::tempdir().unwrap();
        let exe = work.path().join("extension");
        std::fs::write(&exe, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let (listener, socket) = dir.bind("silent").unwrap();
        let process = Process::spawn(
            "silent",
            &exe,
            work.path(),
            &listener,
            "secret",
            &dir.socket("host"),
        )
        .unwrap();
        // Keep the listener alive in the daemon too: connections queue, nothing answers.
        std::mem::forget(listener);
        let target = Target {
            socket,
            secret: "secret".into(),
        };
        (target, process, work)
    }

    #[tokio::test]
    async fn a_process_that_never_answers_is_cut_off_at_the_deadline() {
        let dir = SocketDir::create().unwrap();
        let (target, mut process, _work) = silent_process(&dir, "sleep 30");
        let started = Instant::now();
        let why = handshake(&target, &mut process, Duration::from_millis(300))
            .await
            .unwrap_err();
        assert!(why.contains("did not answer"), "{why}");
        assert!(started.elapsed() < Duration::from_secs(5));
        process.stop().await;
    }

    #[tokio::test]
    async fn a_dropped_connection_of_a_dead_process_says_it_exited() {
        let dir = SocketDir::create().unwrap();
        let (_target, mut process, _work) = silent_process(&dir, "exit 3");
        let why = explain_exit(
            &mut process,
            "when told to start",
            "connection closed".into(),
        )
        .await;
        assert!(
            why.contains("exited") && why.contains("when told to start"),
            "{why}"
        );
        let other = SocketDir::create().unwrap();
        let (_target, mut alive, _work) = silent_process(&other, "sleep 30");
        let why = explain_exit(&mut alive, "when told to start", "connection closed".into()).await;
        assert_eq!(why, "connection closed");
        alive.stop().await;
    }

    #[tokio::test]
    async fn a_process_that_exits_first_says_so_before_the_deadline() {
        let dir = SocketDir::create().unwrap();
        let (target, mut process, _work) = silent_process(&dir, "exit 3");
        let why = handshake(&target, &mut process, Duration::from_secs(10))
            .await
            .unwrap_err();
        assert!(why.contains("exited"), "{why}");
    }
}
