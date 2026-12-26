//! Layer 3a — shared terminal (#869, story #867, ADR-0075) over the real
//! terminal socket `WS /sessions/<id>/pty?poste=<id>` and a real tmux server.
//!
//! What is observed is external only: the role frames each socket receives, the
//! tmux window's real size, the client flags tmux reports, and what reaches the
//! pane. Between two postes the first arrived pilots: its size is the window's,
//! a spectator's client carries `ignore-size` and its keystrokes are dropped.

use std::time::Duration;

use crate::common::TestDaemon;
use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::protocol::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

fn tmux_available() -> bool {
    std::process::Command::new("tmux")
        .arg("-V")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn tmux(socket: &str, args: &[&str]) -> String {
    let out = std::process::Command::new("tmux")
        .arg("-L")
        .arg(socket)
        .args(args)
        .output()
        .expect("failed to run tmux");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A session whose pane just sleeps: the tty echoes what reaches it, so
/// `capture-pane` shows typed input. Not `cat`: a pane running `cat` dies with the
/// first client that leaves, which would end the session under the test.
fn create_session(socket: &str, name: &str) {
    let _ = tmux(socket, &["kill-session", "-t", name]);
    let status = std::process::Command::new("tmux")
        .args(["-L", socket, "new-session", "-d", "-s", name, "sleep 600"])
        .status()
        .expect("failed to run tmux");
    assert!(status.success(), "tmux new-session should succeed");
}

/// `(width, height)` of the session's window.
fn window_size(socket: &str, session: &str) -> (u16, u16) {
    let out = tmux(
        socket,
        &[
            "display",
            "-p",
            "-t",
            session,
            "#{window_width}x#{window_height}",
        ],
    );
    let (w, h) = out.split_once('x').unwrap_or(("0", "0"));
    (w.parse().unwrap_or(0), h.parse().unwrap_or(0))
}

/// The window has the size of a client of `cols × rows`: the status line (when
/// the user's tmux config keeps it) takes one row off the window.
fn follows(size: (u16, u16), cols: u16, rows: u16) -> bool {
    size.0 == cols && (size.1 == rows || size.1 + 1 == rows)
}

async fn wait_window(socket: &str, session: &str, cols: u16, rows: u16) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let size = window_size(socket, session);
        if follows(size, cols, rows) {
            return;
        }
        if tokio::time::Instant::now() > deadline {
            panic!("window of {session} is {size:?}, expected it to follow {cols}x{rows}");
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// `client_flags` of every client attached to `session`.
fn client_flags(socket: &str, session: &str) -> Vec<String> {
    tmux(
        socket,
        &["list-clients", "-t", session, "-F", "#{client_flags}"],
    )
    .lines()
    .map(str::to_string)
    .collect()
}

async fn wait_ignoring_clients(socket: &str, session: &str, want: usize, total: usize) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let flags = client_flags(socket, session);
        let ignoring = flags.iter().filter(|f| f.contains("ignore-size")).count();
        if flags.len() == total && ignoring == want {
            return;
        }
        if tokio::time::Instant::now() > deadline {
            panic!("expected {want}/{total} clients with ignore-size on {session}, got {flags:?}");
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn connect(daemon: &TestDaemon, session: &str, poste: Option<&str>) -> Ws {
    let url = match poste {
        Some(p) => format!("ws://{}/sessions/{session}/pty?poste={p}", daemon.addr),
        None => format!("ws://{}/sessions/{session}/pty", daemon.addr),
    };
    let (ws, _) = tokio_tungstenite::connect_async(&url)
        .await
        .expect("WS connect should succeed");
    ws
}

async fn resize(ws: &mut Ws, cols: u16, rows: u16) {
    ws.send(Message::Text(
        format!(r#"{{"type":"resize","cols":{cols},"rows":{rows}}}"#).into(),
    ))
    .await
    .unwrap();
}

/// Read frames until a role frame matching `want` arrives; return it.
async fn role_until(ws: &mut Ws, want: impl Fn(&serde_json::Value) -> bool) -> serde_json::Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    let mut seen = Vec::new();
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(remaining, ws.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => {
                let v: serde_json::Value = serde_json::from_str(&text).unwrap();
                if v["type"] == "role" {
                    if want(&v) {
                        return v;
                    }
                    seen.push(v);
                }
            }
            Ok(Some(Ok(_))) => {}
            _ => panic!("no matching role frame; saw {seen:?}"),
        }
    }
}

fn is(role: &'static str) -> impl Fn(&serde_json::Value) -> bool {
    move |v| v["role"] == role
}

fn spectator_of(cols: u16, rows: u16) -> impl Fn(&serde_json::Value) -> bool {
    move |v| v["role"] == "spectator" && v["pilot"]["cols"] == cols && v["pilot"]["rows"] == rows
}

/// Drain whatever is pending, so a later `role_until` only sees new frames.
async fn assert_no_role_frame(ws: &mut Ws, within: Duration) {
    let deadline = tokio::time::Instant::now() + within;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(remaining, ws.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => {
                let v: serde_json::Value = serde_json::from_str(&text).unwrap();
                assert_ne!(v["type"], "role", "unexpected role frame {v}");
            }
            Ok(Some(Ok(_))) => {}
            _ => return,
        }
    }
}

#[tokio::test]
async fn the_window_follows_the_pilot_and_ignores_the_spectator() {
    if !tmux_available() {
        eprintln!("tmux not on PATH — skipping");
        return;
    }
    let daemon = TestDaemon::spawn_nested(|_repo| Ok(())).await.unwrap();
    let socket = daemon.tmux_socket();
    let session = "pdo-shared-term-size";
    create_session(&socket, session);

    // A alone: solo, the window takes its size — today's behaviour.
    let mut a = connect(&daemon, session, Some("posteA")).await;
    role_until(&mut a, is("solo")).await;
    resize(&mut a, 120, 40).await;
    wait_window(&socket, session, 120, 40).await;

    // B arrives, smaller: spectator of A's grid; A pilots, watched once.
    let mut b = connect(&daemon, session, Some("posteB")).await;
    resize(&mut b, 90, 30).await;
    role_until(&mut b, spectator_of(120, 40)).await;
    let pilot = role_until(&mut a, is("pilot")).await;
    assert_eq!(pilot["spectators"], 1);
    wait_ignoring_clients(&socket, session, 1, 2).await;

    // B resizes: the window does not move.
    resize(&mut b, 60, 20).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(
        follows(window_size(&socket, session), 120, 40),
        "a spectator's resize must not weigh on the window: {:?}",
        window_size(&socket, session)
    );

    // A grows: the window follows, and B is told the new grid.
    resize(&mut a, 150, 45).await;
    wait_window(&socket, session, 150, 45).await;
    role_until(&mut b, spectator_of(150, 45)).await;

    let _ = a.close(None).await;
    let _ = b.close(None).await;
    let _ = tmux(&socket, &["kill-session", "-t", session]);
}

#[tokio::test]
async fn a_spectators_keystrokes_never_reach_the_pane() {
    if !tmux_available() {
        eprintln!("tmux not on PATH — skipping");
        return;
    }
    let daemon = TestDaemon::spawn_nested(|_repo| Ok(())).await.unwrap();
    let socket = daemon.tmux_socket();
    let session = "pdo-shared-term-input";
    create_session(&socket, session);

    let mut a = connect(&daemon, session, Some("posteA")).await;
    role_until(&mut a, is("solo")).await;
    let mut b = connect(&daemon, session, Some("posteB")).await;
    role_until(&mut b, is("spectator")).await;
    role_until(&mut a, is("pilot")).await;

    b.send(Message::Binary(b"spectator-typed\r".to_vec().into()))
        .await
        .unwrap();
    a.send(Message::Binary(b"pilot-typed\r".to_vec().into()))
        .await
        .unwrap();

    // The pilot's line lands; by then the spectator's (sent first) would have too.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    let mut pane = String::new();
    while tokio::time::Instant::now() < deadline {
        pane = tmux(&socket, &["capture-pane", "-p", "-t", session]);
        if pane.contains("pilot-typed") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(
        pane.contains("pilot-typed"),
        "pilot input missing: {pane:?}"
    );
    assert!(
        !pane.contains("spectator-typed"),
        "a spectator's input reached the pane: {pane:?}"
    );

    let _ = a.close(None).await;
    let _ = b.close(None).await;
    let _ = tmux(&socket, &["kill-session", "-t", session]);
}

#[tokio::test]
async fn when_the_pilot_leaves_the_hand_goes_to_the_first_arrived_then_solo() {
    if !tmux_available() {
        eprintln!("tmux not on PATH — skipping");
        return;
    }
    let daemon = TestDaemon::spawn_nested(|_repo| Ok(())).await.unwrap();
    let socket = daemon.tmux_socket();
    let session = "pdo-shared-term-handover";
    create_session(&socket, session);

    let mut a = connect(&daemon, session, Some("posteA")).await;
    role_until(&mut a, is("solo")).await;
    resize(&mut a, 130, 40).await;
    wait_window(&socket, session, 130, 40).await;

    let mut b = connect(&daemon, session, Some("posteB")).await;
    resize(&mut b, 90, 30).await;
    role_until(&mut b, spectator_of(130, 40)).await;
    let mut c = connect(&daemon, session, Some("posteC")).await;
    resize(&mut c, 70, 25).await;
    role_until(&mut c, spectator_of(130, 40)).await;
    wait_ignoring_clients(&socket, session, 2, 3).await;

    // A leaves: B arrived first among the rest, it pilots; the window takes its size.
    let _ = a.close(None).await;
    drop(a);
    let pilot = role_until(&mut b, is("pilot")).await;
    assert_eq!(pilot["spectators"], 1);
    role_until(&mut c, spectator_of(90, 30)).await;
    wait_ignoring_clients(&socket, session, 1, 2).await;
    wait_window(&socket, session, 90, 30).await;

    // B leaves: C is alone, solo again, and the window is its own.
    let _ = b.close(None).await;
    drop(b);
    role_until(&mut c, is("solo")).await;
    wait_ignoring_clients(&socket, session, 0, 1).await;
    wait_window(&socket, session, 70, 25).await;

    let _ = c.close(None).await;
    let _ = tmux(&socket, &["kill-session", "-t", session]);
}

#[tokio::test]
async fn two_sockets_of_one_poste_have_no_role_and_both_weigh_on_the_size() {
    if !tmux_available() {
        eprintln!("tmux not on PATH — skipping");
        return;
    }
    let daemon = TestDaemon::spawn_nested(|_repo| Ok(())).await.unwrap();
    let socket = daemon.tmux_socket();
    let session = "pdo-shared-term-same-poste";
    create_session(&socket, session);

    let mut t1 = connect(&daemon, session, Some("posteA")).await;
    role_until(&mut t1, is("solo")).await;
    let mut t2 = connect(&daemon, session, Some("posteA")).await;
    role_until(&mut t2, is("solo")).await;
    assert_no_role_frame(&mut t1, Duration::from_millis(300)).await;
    resize(&mut t1, 100, 30).await;
    resize(&mut t2, 100, 30).await;
    wait_window(&socket, session, 100, 30).await;
    wait_ignoring_clients(&socket, session, 0, 2).await;

    // Both tabs type.
    t2.send(Message::Binary(b"second-tab\r".to_vec().into()))
        .await
        .unwrap();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    let mut pane = String::new();
    while tokio::time::Instant::now() < deadline && !pane.contains("second-tab") {
        pane = tmux(&socket, &["capture-pane", "-p", "-t", session]);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(pane.contains("second-tab"), "{pane:?}");

    let _ = t1.close(None).await;
    let _ = t2.close(None).await;
    let _ = tmux(&socket, &["kill-session", "-t", session]);
}

#[tokio::test]
async fn a_socket_without_poste_counts_as_a_poste_of_its_own() {
    if !tmux_available() {
        eprintln!("tmux not on PATH — skipping");
        return;
    }
    let daemon = TestDaemon::spawn_nested(|_repo| Ok(())).await.unwrap();
    let socket = daemon.tmux_socket();
    let session = "pdo-shared-term-anonymous";
    create_session(&socket, session);

    let mut x = connect(&daemon, session, None).await;
    role_until(&mut x, is("solo")).await;
    let mut y = connect(&daemon, session, None).await;
    role_until(&mut y, is("spectator")).await;
    role_until(&mut x, is("pilot")).await;

    let _ = x.close(None).await;
    let _ = y.close(None).await;
    let _ = tmux(&socket, &["kill-session", "-t", session]);
}

/// ADR-0069 × ADR-0075: only the pilot's Enter lifts a declared wait.
#[tokio::test]
async fn a_spectators_enter_does_not_lift_a_declared_wait() {
    use crate::declared_wait::{create_run, get_json, seed, wait_node_status, wait_user, PARENT};

    if !tmux_available() {
        eprintln!("tmux not on PATH — skipping");
        return;
    }
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let run_id = create_run(&daemon, PARENT, None).await;
    wait_node_status(&daemon, &run_id, "worker", "running").await;
    let (status, body) = wait_user(&daemon, &run_id, "worker", Some("Strip or card?")).await;
    assert_eq!(status, 200, "{body}");

    let session = pdo_session::domain::names::node_session_name(&run_id, "worker", 1);
    let mut a = connect(&daemon, &session, Some("posteA")).await;
    role_until(&mut a, is("solo")).await;
    let mut b = connect(&daemon, &session, Some("posteB")).await;
    role_until(&mut b, is("spectator")).await;

    b.send(Message::Binary(b"card\r".to_vec().into()))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(400)).await;
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(
        run["nodes"]["worker"]["status"], "awaiting_user",
        "a spectator's Enter must not lift the wait: {run}"
    );

    a.send(Message::Binary(b"strip\r".to_vec().into()))
        .await
        .unwrap();
    wait_node_status(&daemon, &run_id, "worker", "running").await;

    let _ = a.close(None).await;
    let _ = b.close(None).await;
}

// --- #870: taking control ---

async fn take_control(ws: &mut Ws) {
    ws.send(Message::Text(r#"{"type":"take_control"}"#.into()))
        .await
        .unwrap();
}

/// `client_pid` of every client attached to `session`, sorted.
fn client_pids(socket: &str, session: &str) -> Vec<String> {
    let mut pids: Vec<String> = tmux(
        socket,
        &["list-clients", "-t", session, "-F", "#{client_pid}"],
    )
    .lines()
    .map(str::to_string)
    .collect();
    pids.sort();
    pids
}

/// Wait until the pane shows `needle`; return the pane.
async fn pane_until(socket: &str, session: &str, needle: &str) -> String {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    let mut pane = String::new();
    while tokio::time::Instant::now() < deadline {
        pane = tmux(socket, &["capture-pane", "-p", "-t", session]);
        if pane.contains(needle) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    pane
}

#[tokio::test]
async fn a_spectator_takes_control_the_window_and_the_keyboard_follow_it() {
    if !tmux_available() {
        eprintln!("tmux not on PATH — skipping");
        return;
    }
    let daemon = TestDaemon::spawn_nested(|_repo| Ok(())).await.unwrap();
    let socket = daemon.tmux_socket();
    let session = "pdo-shared-term-take";
    create_session(&socket, session);

    let mut a = connect(&daemon, session, Some("posteA")).await;
    role_until(&mut a, is("solo")).await;
    resize(&mut a, 140, 42).await;
    wait_window(&socket, session, 140, 42).await;

    let mut b = connect(&daemon, session, Some("posteB")).await;
    resize(&mut b, 90, 30).await;
    role_until(&mut b, spectator_of(140, 42)).await;
    role_until(&mut a, is("pilot")).await;
    wait_ignoring_clients(&socket, session, 1, 2).await;
    let pids_before = client_pids(&socket, session);
    assert_eq!(pids_before.len(), 2);

    // B takes control: B pilots, A watches B's grid; the window takes B's size.
    take_control(&mut b).await;
    let pilot = role_until(&mut b, is("pilot")).await;
    assert_eq!(pilot["spectators"], 1);
    role_until(&mut a, spectator_of(90, 30)).await;
    wait_window(&socket, session, 90, 30).await;
    wait_ignoring_clients(&socket, session, 1, 2).await;

    // No tmux client was re-attached: same count, same processes.
    assert_eq!(client_pids(&socket, session), pids_before);

    // B's keystrokes land, A's no longer do.
    a.send(Message::Binary(b"former-pilot-typed\r".to_vec().into()))
        .await
        .unwrap();
    b.send(Message::Binary(b"new-pilot-typed\r".to_vec().into()))
        .await
        .unwrap();
    let pane = pane_until(&socket, session, "new-pilot-typed").await;
    assert!(
        pane.contains("new-pilot-typed"),
        "new pilot input missing: {pane:?}"
    );
    assert!(
        !pane.contains("former-pilot-typed"),
        "the former pilot's input reached the pane: {pane:?}"
    );

    // A's resizes no longer weigh on the window; B's do.
    resize(&mut a, 60, 20).await;
    resize(&mut b, 100, 32).await;
    wait_window(&socket, session, 100, 32).await;
    role_until(&mut a, spectator_of(100, 32)).await;

    let _ = a.close(None).await;
    let _ = b.close(None).await;
    let _ = tmux(&socket, &["kill-session", "-t", session]);
}

#[tokio::test]
async fn take_control_from_the_pilot_or_a_solo_terminal_is_ignored() {
    if !tmux_available() {
        eprintln!("tmux not on PATH — skipping");
        return;
    }
    let daemon = TestDaemon::spawn_nested(|_repo| Ok(())).await.unwrap();
    let socket = daemon.tmux_socket();
    let session = "pdo-shared-term-take-noop";
    create_session(&socket, session);

    // Solo: nothing changes, and nothing reaches the pane.
    let mut a = connect(&daemon, session, Some("posteA")).await;
    role_until(&mut a, is("solo")).await;
    resize(&mut a, 120, 40).await;
    wait_window(&socket, session, 120, 40).await;
    take_control(&mut a).await;
    assert_no_role_frame(&mut a, Duration::from_millis(300)).await;

    // The pilot asking for the hand it holds: no frame, same roles, same window.
    let mut b = connect(&daemon, session, Some("posteB")).await;
    resize(&mut b, 80, 24).await;
    role_until(&mut b, spectator_of(120, 40)).await;
    role_until(&mut a, is("pilot")).await;
    take_control(&mut a).await;
    assert_no_role_frame(&mut a, Duration::from_millis(300)).await;
    assert_no_role_frame(&mut b, Duration::from_millis(100)).await;
    assert!(follows(window_size(&socket, session), 120, 40));
    wait_ignoring_clients(&socket, session, 1, 2).await;

    let pane = tmux(&socket, &["capture-pane", "-p", "-t", session]);
    assert!(!pane.contains("take_control"), "{pane:?}");

    let _ = a.close(None).await;
    let _ = b.close(None).await;
    let _ = tmux(&socket, &["kill-session", "-t", session]);
}

#[tokio::test]
async fn taking_control_of_one_terminal_leaves_the_other_alone() {
    if !tmux_available() {
        eprintln!("tmux not on PATH — skipping");
        return;
    }
    let daemon = TestDaemon::spawn_nested(|_repo| Ok(())).await.unwrap();
    let socket = daemon.tmux_socket();
    let one = "pdo-shared-term-one";
    let two = "pdo-shared-term-two";
    create_session(&socket, one);
    create_session(&socket, two);

    let mut a1 = connect(&daemon, one, Some("posteA")).await;
    role_until(&mut a1, is("solo")).await;
    let mut b1 = connect(&daemon, one, Some("posteB")).await;
    role_until(&mut b1, is("spectator")).await;
    let mut a2 = connect(&daemon, two, Some("posteA")).await;
    role_until(&mut a2, is("solo")).await;
    let mut b2 = connect(&daemon, two, Some("posteB")).await;
    role_until(&mut b2, is("spectator")).await;
    role_until(&mut a2, is("pilot")).await;

    take_control(&mut b1).await;
    role_until(&mut b1, is("pilot")).await;
    role_until(&mut a1, is("spectator")).await;
    assert_no_role_frame(&mut a2, Duration::from_millis(300)).await;
    assert_no_role_frame(&mut b2, Duration::from_millis(100)).await;

    // On the second terminal A still types and B still does not.
    b2.send(Message::Binary(b"b-on-two\r".to_vec().into()))
        .await
        .unwrap();
    a2.send(Message::Binary(b"a-on-two\r".to_vec().into()))
        .await
        .unwrap();
    let pane = pane_until(&socket, two, "a-on-two").await;
    assert!(pane.contains("a-on-two"), "{pane:?}");
    assert!(!pane.contains("b-on-two"), "{pane:?}");

    for ws in [&mut a1, &mut b1, &mut a2, &mut b2] {
        let _ = ws.close(None).await;
    }
    let _ = tmux(&socket, &["kill-session", "-t", one]);
    let _ = tmux(&socket, &["kill-session", "-t", two]);
}

/// ADR-0069 × ADR-0075 × #870: after a take-over, the new pilot's Enter lifts a
/// declared wait and the former pilot's does not.
#[tokio::test]
async fn after_a_take_over_only_the_new_pilot_lifts_a_declared_wait() {
    use crate::declared_wait::{create_run, get_json, seed, wait_node_status, wait_user, PARENT};

    if !tmux_available() {
        eprintln!("tmux not on PATH — skipping");
        return;
    }
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let run_id = create_run(&daemon, PARENT, None).await;
    wait_node_status(&daemon, &run_id, "worker", "running").await;
    let (status, body) = wait_user(&daemon, &run_id, "worker", Some("Strip or card?")).await;
    assert_eq!(status, 200, "{body}");

    let session = pdo_session::domain::names::node_session_name(&run_id, "worker", 1);
    let mut a = connect(&daemon, &session, Some("posteA")).await;
    role_until(&mut a, is("solo")).await;
    let mut b = connect(&daemon, &session, Some("posteB")).await;
    role_until(&mut b, is("spectator")).await;
    role_until(&mut a, is("pilot")).await;

    take_control(&mut b).await;
    role_until(&mut b, is("pilot")).await;
    role_until(&mut a, is("spectator")).await;

    a.send(Message::Binary(b"strip\r".to_vec().into()))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(400)).await;
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(
        run["nodes"]["worker"]["status"], "awaiting_user",
        "the former pilot's Enter must not lift the wait: {run}"
    );

    b.send(Message::Binary(b"card\r".to_vec().into()))
        .await
        .unwrap();
    wait_node_status(&daemon, &run_id, "worker", "running").await;

    let _ = a.close(None).await;
    let _ = b.close(None).await;
}

// --- CORE-693: typing in a terminal scrolled up ---

/// One notch of the wheel up, as xterm.js reports it.
const WHEEL_UP: &[u8] = b"\x1b[<64;10;10M";

/// A session whose program prints more than a screen, then writes each line it
/// reads in a file: what it **read**, where an echo would hide a cut message.
struct Reader {
    socket: String,
    session: &'static str,
    dir: tempfile::TempDir,
}

impl Reader {
    async fn start(daemon: &TestDaemon, session: &'static str) -> Self {
        let socket = daemon.tmux_socket();
        let dir = tempfile::tempdir().unwrap();
        let script = "seq 1 220; while IFS= read -r line; do printf '%s\\n' \"$line\" >> got; done";
        let cwd = dir.path().to_str().unwrap();
        tmux(
            &socket,
            &[
                "new-session",
                "-d",
                "-s",
                session,
                "-c",
                cwd,
                "bash",
                "-c",
                script,
            ],
        );
        tmux(&socket, &["set-option", "-t", session, "mouse", "on"]);
        // Escape leaves the mode in the emacs keys only; an `EDITOR` naming vi
        // would pick the others.
        tmux(
            &socket,
            &["set-option", "-w", "-t", session, "mode-keys", "emacs"],
        );
        let pane = pane_until(&socket, session, "220").await;
        assert!(pane.contains("220"), "{pane:?}");
        Self {
            socket,
            session,
            dir,
        }
    }

    /// A browser's terminal on it, once tmux counts its client.
    async fn open(&self, daemon: &TestDaemon) -> Ws {
        let mut ws = connect(daemon, self.session, Some("posteA")).await;
        role_until(&mut ws, is("solo")).await;
        wait_ignoring_clients(&self.socket, self.session, 0, 1).await;
        ws
    }

    /// How far up the pane is scrolled, `None` out of copy mode.
    fn scrolled(&self) -> Option<u32> {
        let format = "#{pane_in_mode} #{scroll_position}";
        let out = tmux(&self.socket, &["display", "-p", "-t", self.session, format]);
        out.strip_prefix("1 ").and_then(|n| n.parse().ok())
    }

    async fn scrolled_when(&self, what: &str, want: impl Fn(Option<u32>) -> bool) -> Option<u32> {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            let scrolled = self.scrolled();
            if want(scrolled) {
                return scrolled;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "{what}: scroll position {scrolled:?}"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Two notches: the first enters copy mode, the second scrolls.
    async fn wheel_up(&self, ws: &mut Ws) -> u32 {
        send(ws, WHEEL_UP).await;
        send(ws, WHEEL_UP).await;
        self.scrolled_when("the wheel scrolls", |at| at.is_some_and(|n| n > 0))
            .await
            .unwrap()
    }

    fn got(&self) -> String {
        std::fs::read_to_string(self.dir.path().join("got")).unwrap_or_default()
    }

    /// The program read exactly `lines`.
    async fn reads(&self, lines: &str) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        while self.got() != lines && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(self.got(), lines);
    }
}

async fn send(ws: &mut Ws, bytes: &[u8]) {
    ws.send(Message::Binary(bytes.to_vec().into()))
        .await
        .unwrap();
}

/// Each key in a frame of its own, as a person types.
async fn type_keys(ws: &mut Ws, text: &str) {
    for key in text.chars() {
        send(ws, key.to_string().as_bytes()).await;
    }
}

#[tokio::test]
async fn text_typed_or_pasted_after_a_scroll_reaches_the_program_whole() {
    if !tmux_available() {
        eprintln!("tmux not on PATH — skipping");
        return;
    }
    let daemon = TestDaemon::spawn_nested(|_repo| Ok(())).await.unwrap();
    let reader = Reader::start(&daemon, "pdo-scrolled-typing").await;
    let mut ws = reader.open(&daemon).await;

    reader.wheel_up(&mut ws).await;
    type_keys(&mut ws, "Go on, please\r").await;
    reader.reads("Go on, please\n").await;
    assert_eq!(reader.scrolled(), None, "back at the end");

    // Without a Space, whose page down would have left the mode.
    reader.wheel_up(&mut ws).await;
    type_keys(&mut ws, "ok\r").await;
    reader.reads("Go on, please\nok\n").await;

    let _ = ws.close(None).await;
}

#[tokio::test]
async fn a_paste_after_a_scroll_reaches_the_program_whole() {
    if !tmux_available() {
        eprintln!("tmux not on PATH — skipping");
        return;
    }
    let daemon = TestDaemon::spawn_nested(|_repo| Ok(())).await.unwrap();
    let reader = Reader::start(&daemon, "pdo-scrolled-paste").await;
    let mut ws = reader.open(&daemon).await;

    reader.wheel_up(&mut ws).await;
    send(&mut ws, b"\x1b[200~a pasted answer\x1b[201~").await;
    send(&mut ws, b"\r").await;
    reader.reads("a pasted answer\n").await;

    let _ = ws.close(None).await;
}

/// The pane stays scrolled when its reader leaves: the next connection, which
/// saw no wheel, types into it all the same.
#[tokio::test]
async fn text_typed_in_a_terminal_left_scrolled_reaches_the_program() {
    if !tmux_available() {
        eprintln!("tmux not on PATH — skipping");
        return;
    }
    let daemon = TestDaemon::spawn_nested(|_repo| Ok(())).await.unwrap();
    let reader = Reader::start(&daemon, "pdo-scrolled-left").await;
    let mut ws = reader.open(&daemon).await;
    reader.wheel_up(&mut ws).await;
    let _ = ws.close(None).await;
    drop(ws);
    wait_ignoring_clients(&reader.socket, reader.session, 0, 0).await;
    assert!(reader.scrolled().is_some(), "still scrolled");

    let mut ws = reader.open(&daemon).await;
    type_keys(&mut ws, "ok\r").await;
    reader.reads("ok\n").await;

    let _ = ws.close(None).await;
}

#[tokio::test]
async fn page_up_scrolls_on_and_escape_only_goes_back_to_the_end() {
    if !tmux_available() {
        eprintln!("tmux not on PATH — skipping");
        return;
    }
    let daemon = TestDaemon::spawn_nested(|_repo| Ok(())).await.unwrap();
    let reader = Reader::start(&daemon, "pdo-scrolled-keys").await;
    let mut ws = reader.open(&daemon).await;

    let wheel = reader.wheel_up(&mut ws).await;
    send(&mut ws, b"\x1b[5~").await;
    reader
        .scrolled_when("PageUp goes further up", |at| at.is_some_and(|n| n > wheel))
        .await;
    send(&mut ws, b"\x1b").await;
    reader
        .scrolled_when("Escape goes back to the end", |at| at.is_none())
        .await;

    // An Escape or a PageUp the program had read would precede this line.
    type_keys(&mut ws, "ok\r").await;
    reader.reads("ok\n").await;

    let _ = ws.close(None).await;
}

#[tokio::test]
async fn a_spectators_keys_leave_the_pilots_view_scrolled() {
    if !tmux_available() {
        eprintln!("tmux not on PATH — skipping");
        return;
    }
    let daemon = TestDaemon::spawn_nested(|_repo| Ok(())).await.unwrap();
    let reader = Reader::start(&daemon, "pdo-scrolled-spectator").await;
    let mut a = reader.open(&daemon).await;
    let mut b = connect(&daemon, reader.session, Some("posteB")).await;
    role_until(&mut b, is("spectator")).await;
    role_until(&mut a, is("pilot")).await;
    let wheel = reader.wheel_up(&mut a).await;

    type_keys(&mut b, "hello there\r").await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(reader.scrolled(), Some(wheel), "the pilot's view");

    type_keys(&mut a, "ok\r").await;
    reader.reads("ok\n").await;

    let _ = a.close(None).await;
    let _ = b.close(None).await;
}

/// Ask the daemon to interrupt the agent, as the Chat view's button does;
/// returns whether the key was pressed.
async fn interrupt(ws: &mut Ws) -> bool {
    ws.send(Message::Text(r#"{"type":"interrupt"}"#.into()))
        .await
        .unwrap();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        match tokio::time::timeout_at(deadline, ws.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => {
                let v: serde_json::Value = serde_json::from_str(&text).unwrap();
                if v["type"] == "interrupted" {
                    return v["sent"].as_bool().unwrap();
                }
            }
            Ok(Some(Ok(_))) => {}
            other => panic!("the interrupt got no answer: {other:?}"),
        }
    }
}

/// CORE-693: unlike a person's Escape, which only leaves the scroll, an
/// interrupt is for the agent, and the socket may close right after its answer.
#[tokio::test]
async fn an_interrupt_reaches_the_program_even_scrolled_up() {
    if !tmux_available() {
        eprintln!("tmux not on PATH — skipping");
        return;
    }
    let daemon = TestDaemon::spawn_nested(|_repo| Ok(())).await.unwrap();
    let reader = Reader::start(&daemon, "pdo-interrupt").await;

    let mut ws = reader.open(&daemon).await;
    assert!(interrupt(&mut ws).await, "at the end");
    reader.wheel_up(&mut ws).await;
    assert!(interrupt(&mut ws).await, "scrolled up");
    let _ = ws.close(None).await;
    drop(ws);

    // Enter submits what the program was sent: one Escape per interrupt.
    tmux(
        &reader.socket,
        &["send-keys", "-t", reader.session, "Enter"],
    );
    reader.reads("\u{1b}\u{1b}\n").await;
}

#[tokio::test]
async fn a_spectators_interrupt_is_refused_and_touches_nothing() {
    if !tmux_available() {
        eprintln!("tmux not on PATH — skipping");
        return;
    }
    let daemon = TestDaemon::spawn_nested(|_repo| Ok(())).await.unwrap();
    let reader = Reader::start(&daemon, "pdo-interrupt-spectator").await;
    let mut a = reader.open(&daemon).await;
    let mut b = connect(&daemon, reader.session, Some("posteB")).await;
    role_until(&mut b, is("spectator")).await;
    role_until(&mut a, is("pilot")).await;
    let wheel = reader.wheel_up(&mut a).await;

    assert!(!interrupt(&mut b).await, "a spectator only watches");
    assert_eq!(reader.scrolled(), Some(wheel), "the pilot's view");
    type_keys(&mut a, "ok\r").await;
    reader.reads("ok\n").await;

    let _ = a.close(None).await;
    let _ = b.close(None).await;
}
