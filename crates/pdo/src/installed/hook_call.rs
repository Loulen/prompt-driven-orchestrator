//! One hook call to an extension's process: a blocking HTTP request over the
//! channel's Unix socket, cut off at a deadline.
//!
//! The hooks of the extension API are synchronous and the core calls them
//! from async handlers, so the call blocks its thread (declared to tokio with
//! `block_in_place` when the runtime can move the worker's other tasks away).
//! A plain `std` socket with timeouts keeps the deadline exact, whatever the
//! process does: answer late, never answer, or die half way.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

use pdo_extension_api::channel::SECRET_HEADER;

/// Why a hook call gave no answer.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum CallError {
    /// The deadline passed (connecting, writing or waiting for the answer).
    TimedOut,
    /// The process could not be reached, or cut the connection.
    Unreachable(String),
    /// It answered an error status: the hook panicked, or the request was
    /// refused.
    Status(u16),
    /// What it answered is not a valid answer.
    Nonsense(String),
}

impl std::fmt::Display for CallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CallError::TimedOut => write!(f, "it did not answer in time"),
            CallError::Unreachable(why) => write!(f, "it cannot be reached: {why}"),
            CallError::Status(status) => write!(f, "it answered {status}"),
            CallError::Nonsense(why) => write!(f, "its answer is not valid: {why}"),
        }
    }
}

/// Run `call`, which blocks, without starving the daemon's async runtime: on
/// a multi-threaded runtime the worker hands its other tasks away first.
pub(super) fn blocking<T>(call: impl FnOnce() -> T) -> T {
    match tokio::runtime::Handle::try_current() {
        Ok(handle) if handle.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread => {
            tokio::task::block_in_place(call)
        }
        _ => call(),
    }
}

/// `POST path` with `body` (JSON) to the extension listening on `socket`, and
/// the body of its `2xx` answer, within `deadline`.
pub(super) fn post(
    socket: &Path,
    secret: &str,
    path: &str,
    body: &[u8],
    deadline: Duration,
) -> Result<Vec<u8>, CallError> {
    let limit = Instant::now() + deadline;
    let remaining = || {
        limit
            .checked_duration_since(Instant::now())
            .filter(|left| !left.is_zero())
            .ok_or(CallError::TimedOut)
    };
    // A Unix socket connects at once or fails at once: the deadline is for
    // what comes after.
    let mut stream =
        UnixStream::connect(socket).map_err(|e| CallError::Unreachable(e.to_string()))?;
    stream
        .set_write_timeout(Some(remaining()?))
        .map_err(|e| CallError::Unreachable(e.to_string()))?;
    let head = format!(
        "POST {path} HTTP/1.1\r\nhost: extension\r\n{SECRET_HEADER}: {secret}\r\n\
         content-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        body.len()
    );
    stream
        .write_all(head.as_bytes())
        .and_then(|()| stream.write_all(body))
        .map_err(timed_out_or_unreachable)?;
    let mut answer = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        stream
            .set_read_timeout(Some(remaining()?))
            .map_err(|e| CallError::Unreachable(e.to_string()))?;
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => answer.extend_from_slice(&chunk[..n]),
            Err(e) => return Err(timed_out_or_unreachable(e)),
        }
        if complete(&answer) {
            break;
        }
    }
    parse(&answer)
}

fn timed_out_or_unreachable(error: std::io::Error) -> CallError {
    match error.kind() {
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut => CallError::TimedOut,
        _ => CallError::Unreachable(error.to_string()),
    }
}

/// Where the head of an HTTP message ends: the index of the body.
fn body_start(bytes: &[u8]) -> Option<usize> {
    bytes
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|i| i + 4)
}

/// The value of header `name` in `head` (lowercase name).
fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().skip(1).find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.trim().eq_ignore_ascii_case(name).then(|| value.trim())
    })
}

/// Whether the answer read so far is the whole of it, without waiting for the
/// peer to close: a `content-length` that is reached, or a chunked body that
/// ended.
fn complete(bytes: &[u8]) -> bool {
    let Some(start) = body_start(bytes) else {
        return false;
    };
    let Ok(head) = std::str::from_utf8(&bytes[..start]) else {
        return false;
    };
    let body = &bytes[start..];
    if let Some(length) = header(head, "content-length").and_then(|v| v.parse::<usize>().ok()) {
        return body.len() >= length;
    }
    header(head, "transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case("chunked"))
        && body.ends_with(b"0\r\n\r\n")
}

fn parse(bytes: &[u8]) -> Result<Vec<u8>, CallError> {
    let start = body_start(bytes).ok_or_else(|| CallError::Nonsense("no HTTP answer".into()))?;
    let head = std::str::from_utf8(&bytes[..start])
        .map_err(|_| CallError::Nonsense("an unreadable HTTP head".into()))?;
    let status: u16 = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .ok_or_else(|| CallError::Nonsense("no HTTP status".into()))?;
    if !(200..300).contains(&status) {
        return Err(CallError::Status(status));
    }
    let body = &bytes[start..];
    if header(head, "transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case("chunked")) {
        return unchunk(body);
    }
    match header(head, "content-length").and_then(|v| v.parse::<usize>().ok()) {
        Some(length) if body.len() >= length => Ok(body[..length].to_vec()),
        Some(_) => Err(CallError::Unreachable("the answer was cut short".into())),
        None => Ok(body.to_vec()),
    }
}

fn unchunk(mut body: &[u8]) -> Result<Vec<u8>, CallError> {
    let bad = || CallError::Nonsense("a malformed chunked body".into());
    let mut out = Vec::new();
    loop {
        let line_end = body.windows(2).position(|w| w == b"\r\n").ok_or_else(bad)?;
        let size = std::str::from_utf8(&body[..line_end])
            .ok()
            .and_then(|s| usize::from_str_radix(s.split(';').next()?.trim(), 16).ok())
            .ok_or_else(bad)?;
        body = &body[line_end + 2..];
        if size == 0 {
            return Ok(out);
        }
        if body.len() < size + 2 {
            return Err(bad());
        }
        out.extend_from_slice(&body[..size]);
        body = &body[size + 2..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    /// A one-shot server on a fresh socket: `serve` gets the connection.
    fn server(
        serve: impl FnOnce(UnixStream) + Send + 'static,
    ) -> (std::path::PathBuf, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("s.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        std::thread::spawn(move || {
            if let Ok((stream, _)) = listener.accept() {
                serve(stream);
            }
        });
        (socket, dir)
    }

    fn read_request(stream: &mut UnixStream) -> String {
        let mut seen = Vec::new();
        let mut chunk = [0u8; 1024];
        while !seen.windows(4).any(|w| w == b"\r\n\r\n") || !seen.ends_with(b"}") {
            let n = stream.read(&mut chunk).unwrap();
            if n == 0 {
                break;
            }
            seen.extend_from_slice(&chunk[..n]);
        }
        String::from_utf8_lossy(&seen).into_owned()
    }

    #[test]
    fn the_request_carries_the_secret_and_the_body_and_the_answer_comes_back() {
        let (socket, _dir) = server(|mut stream| {
            let request = read_request(&mut stream);
            assert!(
                request.starts_with("POST /_pdo/hook/authorize HTTP/1.1"),
                "{request}"
            );
            assert!(
                request.contains("x-pdo-extension-secret: s3cret"),
                "{request}"
            );
            assert!(request.ends_with(r#"{"a":1}"#), "{request}");
            stream
                .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 11\r\n\r\n{\"ok\":true}\n")
                .unwrap();
        });
        let answer = post(
            &socket,
            "s3cret",
            "/_pdo/hook/authorize",
            br#"{"a":1}"#,
            Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!(&answer, b"{\"ok\":true}");
    }

    #[test]
    fn a_chunked_answer_is_read_whole() {
        let (socket, _dir) = server(|mut stream| {
            read_request(&mut stream);
            stream
                .write_all(b"HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n")
                .unwrap();
        });
        let answer = post(&socket, "s", "/x", b"{}", Duration::from_secs(5)).unwrap();
        assert_eq!(&answer, b"abcde");
    }

    #[test]
    fn a_process_that_never_answers_is_cut_off_at_the_deadline() {
        let (socket, _dir) = server(|mut stream| {
            read_request(&mut stream);
            std::thread::sleep(Duration::from_secs(3));
        });
        let started = Instant::now();
        let error = post(&socket, "s", "/x", b"{}", Duration::from_millis(200)).unwrap_err();
        assert_eq!(error, CallError::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn an_error_status_a_cut_connection_and_a_missing_socket_are_told_apart() {
        let (socket, _dir) = server(|mut stream| {
            read_request(&mut stream);
            stream
                .write_all(b"HTTP/1.1 500 Internal Server Error\r\ncontent-length: 0\r\n\r\n")
                .unwrap();
        });
        assert_eq!(
            post(&socket, "s", "/x", b"{}", Duration::from_secs(5)).unwrap_err(),
            CallError::Status(500)
        );
        let (socket, _dir) = server(|mut stream| {
            read_request(&mut stream);
            // Dies after the head, before the body it promised.
            stream
                .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 50\r\n\r\n{")
                .unwrap();
        });
        assert!(matches!(
            post(&socket, "s", "/x", b"{}", Duration::from_secs(5)).unwrap_err(),
            CallError::Unreachable(_)
        ));
        assert!(matches!(
            post(
                Path::new("/nonexistent/s.sock"),
                "s",
                "/x",
                b"{}",
                Duration::from_secs(1)
            )
            .unwrap_err(),
            CallError::Unreachable(_)
        ));
    }
}
