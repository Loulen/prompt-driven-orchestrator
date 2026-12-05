//! The daemon's end of the Canal d'extension: the private folder the sockets
//! live in, an HTTP request over a Unix socket, the process started with its
//! listening socket inherited (the form of the channel is in the ADR draft,
//! `docs/adr/draft-une-extension-installee-tourne-dans-son-propre-process.md`).

use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener as StdUnixListener;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use axum::body::Body;
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use pdo_extension_api::channel::{ENV_HOST_SOCKET, ENV_SECRET, LISTEN_FD};
use tokio::process::{Child, ChildStdin, Command};

/// The folder the channel's sockets live in: created by the daemon, readable
/// by its user alone (`0700`), removed with the daemon's supervisor.
#[derive(Debug)]
pub struct SocketDir {
    path: PathBuf,
}

impl SocketDir {
    pub fn create() -> std::io::Result<Self> {
        // Short on purpose: a Unix socket path holds about a hundred bytes.
        let path = std::env::temp_dir().join(format!(
            "pdo-x-{}",
            &uuid::Uuid::new_v4().simple().to_string()[..12]
        ));
        std::fs::create_dir(&path)?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700))?;
        Ok(Self { path })
    }

    /// The path of the socket named `name` in the folder.
    pub fn socket(&self, name: &str) -> PathBuf {
        self.path.join(format!("{name}.sock"))
    }

    /// Bind a listening socket named `name`.
    pub fn bind(&self, name: &str) -> std::io::Result<(StdUnixListener, PathBuf)> {
        let path = self.socket(name);
        let listener = StdUnixListener::bind(&path)?;
        Ok((listener, path))
    }
}

impl Drop for SocketDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// An HTTP request over the Unix socket `socket`: one connection per request,
/// the connection kept open for an upgrade. The answer's body is streamed.
pub async fn send(
    socket: &Path,
    mut request: Request<Body>,
) -> anyhow::Result<Response<hyper::body::Incoming>> {
    use anyhow::Context;
    let stream = tokio::net::UnixStream::connect(socket)
        .await
        .with_context(|| format!("cannot connect to the channel {}", socket.display()))?;
    let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
        .await
        .context("the channel did not speak HTTP")?;
    tokio::spawn(async move {
        // `with_upgrades`: a WebSocket's connection becomes the tunnel.
        let _ = connection.with_upgrades().await;
    });
    request
        .headers_mut()
        .entry(hyper::header::HOST)
        .or_insert(hyper::header::HeaderValue::from_static("extension"));
    sender
        .send_request(request)
        .await
        .context("the extension did not answer")
}

/// A started extension process: it dies with this value, and with the daemon.
pub struct Process {
    child: Child,
    /// The write end of the process's standard input: the process exits when
    /// it reads the end of it, so closing it is the polite way to stop it, and
    /// a daemon that dies closes it for us.
    stdin: Option<ChildStdin>,
}

impl Process {
    /// Start `executable` (in `cwd`) with `listener` as its descriptor
    /// [`LISTEN_FD`], `secret` and the path of the daemon's socket in its
    /// environment, and a pipe as its standard input. Its output goes to the
    /// daemon's log, one line at a time, under `id`.
    pub fn spawn(
        id: &str,
        executable: &Path,
        cwd: &Path,
        listener: &StdUnixListener,
        secret: &str,
        host_socket: &Path,
    ) -> std::io::Result<Self> {
        let fd = listener.as_raw_fd();
        let mut command = std::process::Command::new(executable);
        command
            .current_dir(cwd)
            .env(ENV_SECRET, secret)
            .env(ENV_HOST_SOCKET, host_socket)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // SAFETY: only async-signal-safe calls (`dup2`, `fcntl`) between the
        // fork and the exec, on a descriptor this process owns.
        unsafe {
            command.pre_exec(move || {
                if fd == LISTEN_FD {
                    // Already where it belongs: stop it closing on exec.
                    let flags = libc::fcntl(fd, libc::F_GETFD);
                    if flags < 0 || libc::fcntl(fd, libc::F_SETFD, flags & !libc::FD_CLOEXEC) < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                } else if libc::dup2(fd, LISTEN_FD) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let mut command = Command::from(command);
        command.kill_on_drop(true);
        let mut child = command.spawn()?;
        let stdin = child.stdin.take();
        if let Some(out) = child.stdout.take() {
            forward_lines(id.to_string(), out, false);
        }
        if let Some(err) = child.stderr.take() {
            forward_lines(id.to_string(), err, true);
        }
        Ok(Self { child, stdin })
    }

    /// The operating system's id of the process, while it runs.
    pub fn pid(&self) -> Option<u32> {
        self.child.id()
    }

    /// The exit status, if the process already ended.
    pub fn exited(&mut self) -> Option<std::process::ExitStatus> {
        self.child.try_wait().ok().flatten()
    }

    /// Wait until the process ends.
    pub async fn wait(&mut self) -> std::io::Result<std::process::ExitStatus> {
        self.child.wait().await
    }

    /// Ask the process to stop (close its standard input), give it a moment,
    /// then kill it.
    pub async fn stop(&mut self) {
        drop(self.stdin.take());
        let grace = std::time::Duration::from_secs(2);
        if tokio::time::timeout(grace, self.child.wait())
            .await
            .is_err()
        {
            let _ = self.child.kill().await;
        }
    }
}

/// Log what a process writes, a line at a time, as the extension `id`'s.
fn forward_lines(
    id: String,
    stream: impl tokio::io::AsyncRead + Unpin + Send + 'static,
    error: bool,
) {
    use tokio::io::{AsyncBufReadExt, BufReader};
    tokio::spawn(async move {
        let mut lines = BufReader::new(stream).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if error {
                tracing::warn!(target: "pdo::extension", extension = %id, "{line}");
            } else {
                tracing::info!(target: "pdo::extension", extension = %id, "{line}");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_socket_folder_is_private_and_removed_with_its_owner() {
        let dir = SocketDir::create().unwrap();
        let path = dir.socket("a").parent().unwrap().to_path_buf();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        let (_listener, socket) = dir.bind("a").unwrap();
        assert!(socket.exists());
        assert!(
            socket.as_os_str().len() < 100,
            "a Unix socket path is short"
        );
        drop(dir);
        assert!(!path.exists());
    }
}
