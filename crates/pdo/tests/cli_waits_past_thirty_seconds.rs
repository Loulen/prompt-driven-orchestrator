//! A command waits for its answer as long as the daemon, or the Runner that
//! relays it, takes to give it: `reqwest`'s blocking client gives up after
//! 30 s by default, while a Runner answers a completion asked on a cut link
//! after two minutes. `pdo complete` then said that nothing was decided about
//! a completion the Runner had kept (CORE-727).

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::Command;
use std::time::{Duration, Instant};

/// Past `reqwest`'s 30 s.
const ANSWERED_AFTER: Duration = Duration::from_secs(31);

/// What `path` answers; the completion's answer is the Runner's own.
fn answer_of(path: &str) -> (&'static str, &'static str) {
    if path.ends_with("/done") {
        return (
            "202 Accepted",
            r#"{"ok":true,"accepted":true,"message":"accepted, applied when the link is back"}"#,
        );
    }
    let list = path.starts_with("/runs/reapable") || path.starts_with("/runs?");
    ("200 OK", if list { "[]" } else { r#"{"ok":true}"# })
}

fn answer_late(mut stream: TcpStream) {
    let mut buf = [0u8; 8192];
    let read = stream.read(&mut buf).unwrap_or(0);
    let request = String::from_utf8_lossy(&buf[..read]).into_owned();
    let path = request.split_whitespace().nth(1).unwrap_or_default();
    let (status, body) = answer_of(path);
    // blocking: a thread of the fake server, no tokio runtime here
    std::thread::sleep(ANSWERED_AFTER);
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\
         connection: close\r\n\r\n{body}",
        body.len()
    );
}

/// Every command side by side: the test lasts one late answer.
#[test]
fn a_command_waits_for_an_answer_that_takes_more_than_thirty_seconds() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || answer_late(stream));
        }
    });
    let commands: [&[&str]; 9] = [
        &["complete"],
        &["fail", "--reason", "r"],
        &["skip", "--reason", "r"],
        &["wait-user", "--message", "m"],
        &["disk", "--json"],
        &["reap", "--count"],
        &["run", "list"],
        &["review", "list"],
        &["review", "reply", "rc-001", "--text", "t"],
    ];
    let started = Instant::now();
    let running = commands.map(|args| {
        let child = Command::new(env!("CARGO_BIN_EXE_pdo"))
            .args(args)
            .env("PDO_RUN_ID", "r1")
            .env("PDO_NODE_ID", "solo")
            .env("PDO_NODE_ITER", "1")
            .env("PDO_DAEMON_URL", &url)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("failed to spawn pdo");
        (args, child)
    });
    let mut gave_up = Vec::new();
    for (args, child) in running {
        let output = child.wait_with_output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        if output.status.code() != Some(0) {
            gave_up.push(format!("pdo {}: {stderr}", args.join(" ")));
        } else if args == ["complete"] {
            assert!(stderr.contains("not applied yet"), "{stderr}");
            assert!(stderr.contains("Do NOT run `pdo fail`"), "{stderr}");
        }
    }
    assert!(gave_up.is_empty(), "{}", gave_up.join("\n"));
    assert!(started.elapsed() >= ANSWERED_AFTER, "no late answer");
}
