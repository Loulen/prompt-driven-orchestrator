//! Stage 3 (ADR-0080): the tmux adapter against a real tmux server, on a
//! private socket of its own.

use std::io::Read;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pdo_session::adapters::tmux::TmuxCli;
use pdo_session::application::ports::Tmux;

/// A private socket, killed with its server when the test ends.
struct Server(TmuxCli);

impl Server {
    fn new(tag: &str) -> Self {
        Self(TmuxCli::on_socket(format!(
            "pdo-session-it-{tag}-{}",
            std::process::id()
        )))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = std::process::Command::new("tmux")
            .args(["-L", self.0.socket(), "kill-server"])
            .output();
        remove_socket_file(self.0.socket());
    }
}

/// The folder tmux keeps its `tmux-<uid>` folders in.
fn tmux_tmp() -> PathBuf {
    std::env::var_os("TMUX_TMPDIR")
        .filter(|dir| !dir.is_empty())
        .unwrap_or_else(|| "/tmp".into())
        .into()
}

/// Remove the socket file of `socket` under `${TMUX_TMPDIR:-/tmp}/tmux-*/`:
/// `kill-server` stops the server but leaves the file. The name is this
/// test's own (it embeds the test's pid), so no other server's is touched.
fn remove_socket_file(socket: &str) {
    for dir in std::fs::read_dir(tmux_tmp())
        .into_iter()
        .flatten()
        .flatten()
    {
        if dir.file_name().to_string_lossy().starts_with("tmux-") {
            let _ = std::fs::remove_file(dir.path().join(socket));
        }
    }
}

fn wait_until(mut f: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

#[test]
fn a_session_lives_is_listed_captured_and_killed_on_its_own_socket() {
    let server = Server::new("life");
    let tmux = &server.0;
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(tmux.server_alive(), Some(false), "no server yet");
    tmux.new_session("pdo-it-one", dir.path(), "sleep 30", None)
        .unwrap();
    assert!(tmux.session_exists("pdo-it-one"));
    assert_eq!(tmux.server_alive(), Some(true));
    assert!(tmux.list_pdo_sessions().contains("pdo-it-one"));
    assert!(tmux.capture("pdo-it-one").is_some());

    let err = tmux
        .new_session("pdo-it-one", dir.path(), "sleep 30", Some("shell"))
        .unwrap_err()
        .to_string();
    assert!(
        err.starts_with("tmux new-session (shell) failed:") && err.contains("duplicate session"),
        "{err}"
    );

    tmux.kill("pdo-it-one");
    assert!(!tmux.session_exists("pdo-it-one"));
    assert_eq!(tmux.capture("pdo-it-one"), None);
    tmux.kill("pdo-it-one");
}

/// FP of CORE-227 (C7): without a `~/.tmux.conf`, tmux's green status line
/// took the last row of the PDO terminal. The PDO terminal shows one pane: its
/// sessions carry no status line, whatever the user's configuration says.
#[test]
fn a_session_carries_no_status_line() {
    let server = Server::new("status");
    let tmux = &server.0;
    let dir = tempfile::tempdir().unwrap();
    tmux.new_session("pdo-it-status", dir.path(), "sleep 30", None)
        .unwrap();
    let out = std::process::Command::new("tmux")
        .args([
            "-L",
            tmux.socket(),
            "show-options",
            "-t",
            "pdo-it-status",
            "-v",
            "status",
        ])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "off");
}

#[test]
fn keystrokes_and_a_paste_reach_the_pane() {
    let server = Server::new("text");
    let tmux = &server.0;
    let dir = tempfile::tempdir().unwrap();
    tmux.new_session("pdo-it-text", dir.path(), "cat", None)
        .unwrap();
    tmux.send_keys("pdo-it-text", "typed line");
    tmux.paste("pdo-it-text", "pasted one\npasted two");
    assert!(
        wait_until(|| {
            let pane = tmux.capture("pdo-it-text").unwrap_or_default();
            pane.contains("typed line") && pane.contains("pasted two")
        }),
        "{:?}",
        tmux.capture("pdo-it-text")
    );
}

#[test]
fn another_socket_sees_nothing_of_this_one() {
    let a = Server::new("a");
    let b = Server::new("b");
    a.0.new_session("pdo-it-mine", Path::new("/"), "sleep 30", None)
        .unwrap();
    assert!(a.0.session_exists("pdo-it-mine"));
    assert!(!b.0.session_exists("pdo-it-mine"));
    assert!(b.0.list_pdo_sessions().is_empty());
}

#[test]
fn a_client_that_is_not_attached_cannot_have_its_size_flag_flipped() {
    let server = Server::new("clients");
    let tmux = &server.0;
    tmux.new_session("pdo-it-clients", Path::new("/"), "sleep 30", None)
        .unwrap();
    assert!(!tmux.set_client_ignore_size(u32::MAX, true));
    assert_eq!(
        tmux.attach_argv("pdo-it-clients", true),
        [
            "tmux",
            "-L",
            tmux.socket(),
            "attach",
            "-t",
            "pdo-it-clients",
            "-f",
            "ignore-size"
        ]
    );
}

/// FP of CORE-227: a harness that dies four seconds after its start was told
/// « ended 19 s after it started », the time the liveness sweep took to see it.
/// The adapter keeps the moment tmux closed the session, so the sweep measures
/// the session's real lifetime.
#[test]
fn a_closed_session_leaves_the_moment_it_closed() {
    let server = Server::new("closed");
    let tmux = &server.0;
    let dir = tempfile::tempdir().unwrap();
    // The server outlives the session that dies (it exits with its last one).
    tmux.new_session("pdo-it-keep", dir.path(), "sleep 30", None)
        .unwrap();
    let before = std::time::SystemTime::now();
    tmux.new_session("pdo-it brief;$(touch pwned)", dir.path(), "sleep 1", None)
        .unwrap();
    assert_eq!(
        tmux.session_closed_at("pdo-it brief;$(touch pwned)"),
        None,
        "still alive"
    );
    assert!(wait_until(|| tmux
        .session_closed_at("pdo-it brief;$(touch pwned)")
        .is_some()));

    // Read well after the close: the time is the close's, not the read's
    // (whole seconds, so up to one second earlier than the close itself).
    std::thread::sleep(Duration::from_secs(2));
    let closed = tmux
        .session_closed_at("pdo-it brief;$(touch pwned)")
        .unwrap();
    let read = std::time::SystemTime::now();
    assert!(
        closed + Duration::from_secs(1) >= before,
        "{closed:?} vs {before:?}"
    );
    assert!(
        read.duration_since(closed).unwrap() >= Duration::from_secs(2),
        "{closed:?}"
    );
    assert!(closed.duration_since(before).unwrap_or_default() < Duration::from_secs(4));
    assert_eq!(tmux.session_closed_at("pdo-it-keep"), None);
    // The name reached the hook's shell as a name, never as a command.
    assert!(!dir.path().join("pwned").exists());
    assert!(!Path::new("pwned").exists());

    // The same name again (a relaunched iteration): alive, so not closed.
    tmux.new_session("pdo-it brief;$(touch pwned)", dir.path(), "sleep 30", None)
        .unwrap();
    assert_eq!(tmux.session_closed_at("pdo-it brief;$(touch pwned)"), None);
    assert_eq!(tmux.session_closed_at("pdo-it-never"), None);
}

/// A socket that keeps dead panes tells the exit and the last lines, then
/// closes a pane nobody read once the grace is over: a reader gone (a Runner
/// killed) leaves no tmux server behind.
#[test]
fn a_dead_pane_is_readable_then_closed_by_tmux_once_its_grace_is_over() {
    let server = Server(
        TmuxCli::on_socket(format!("pdo-session-it-grace-{}", std::process::id()))
            .keeping_dead_panes_for(Duration::from_secs(1)),
    );
    let tmux = &server.0;
    let dir = tempfile::tempdir().unwrap();
    tmux.new_session("pdo-it-dies", dir.path(), "echo last-words; exit 3", None)
        .unwrap();
    assert!(wait_until(|| tmux.pane_exit("pdo-it-dies").is_some()));
    assert_eq!(
        tmux.pane_exit("pdo-it-dies"),
        Some(pdo_session::application::ports::PaneExit::Code(3))
    );
    assert!(tmux.capture("pdo-it-dies").unwrap().contains("last-words"));

    assert!(
        wait_until(|| !tmux.session_exists("pdo-it-dies")),
        "tmux closed the dead pane after its grace"
    );
    assert!(
        wait_until(|| tmux.server_alive() == Some(false)),
        "and the server exited"
    );
}

/// CORE-404 (F4 of CORE-399): tmux 3.4 sometimes misses the `SIGCHLD` of a
/// pane's process, which stays a zombie: the pane reads dead with no exit
/// status, about one run in three of a process that lived a moment. Read as
/// the Runner does, often, from the first read of the dead pane, every run
/// tells its exit code.
#[test]
fn a_kept_dead_pane_tells_its_exit_code_on_every_run() {
    let server = Server(
        TmuxCli::on_socket(format!("pdo-session-it-kept-runs-{}", std::process::id()))
            .keeping_dead_panes(),
    );
    let tmux = &server.0;
    let dir = tempfile::tempdir().unwrap();
    // A live session keeps the server up between runs, as on a Runner.
    tmux.new_session("pdo-it-keep-alive", dir.path(), "sleep 60", None)
        .unwrap();
    for run in 0..20 {
        let name = format!("pdo-it-run-{run}");
        tmux.new_session(&name, dir.path(), "echo a line; sleep 0.2; exit 7", None)
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let exit = loop {
            if let Some(exit) = tmux.pane_exit(&name) {
                break exit;
            }
            assert!(
                Instant::now() < deadline,
                "run {run}: the dead pane is kept"
            );
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(
            exit,
            pdo_session::application::ports::PaneExit::Code(7),
            "run {run}"
        );
        tmux.kill(&name);
    }
}

/// The close of a dead pane never hits a live one: a session read and closed,
/// its server gone, a new server numbers its first pane `%0` again; when the
/// old grace is over, the live session is still there.
#[test]
fn the_close_of_a_dead_pane_spares_a_live_pane_of_a_new_server() {
    let server = Server(
        TmuxCli::on_socket(format!("pdo-session-it-spare-{}", std::process::id()))
            .keeping_dead_panes_for(Duration::from_secs(2)),
    );
    let tmux = &server.0;
    let dir = tempfile::tempdir().unwrap();
    tmux.new_session("pdo-it-read", dir.path(), "exit 1", None)
        .unwrap();
    assert!(wait_until(|| tmux.pane_exit("pdo-it-read").is_some()));
    tmux.kill("pdo-it-read");
    assert!(wait_until(|| tmux.server_alive() == Some(false)));

    tmux.new_session("pdo-it-live", dir.path(), "sleep 30", None)
        .unwrap();
    std::thread::sleep(Duration::from_secs(3));
    assert!(
        tmux.session_exists("pdo-it-live"),
        "the old pane's close spared the new live one"
    );
}

/// CORE-488: a Réponse is typed through the Profil de saisie — each line
/// literally, the line breaks with the harness's newline key (`C-j`), never an
/// Enter. Behind `stty -icrnl`, an Enter would show as `^M`.
#[test]
fn a_multi_line_text_is_typed_without_being_submitted() {
    let server = Server::new("typed");
    let tmux = &server.0;
    let dir = tempfile::tempdir().unwrap();
    tmux.new_session("pdo-it-typed", dir.path(), "stty -icrnl; cat -v", None)
        .unwrap();
    let profile = pdo_harness::registry::prompt_box();
    for key in profile.type_keys("Keep <b>30</b> days.\nAnd log it.") {
        assert!(tmux.send_keystroke("pdo-it-typed", &key));
    }
    assert!(
        wait_until(|| {
            let pane = tmux.capture("pdo-it-typed").unwrap_or_default();
            pane.matches("Keep <b>30</b> days.").count() == 2 && pane.contains("And log it.")
        }),
        "{:?}",
        tmux.capture("pdo-it-typed")
    );
    std::thread::sleep(Duration::from_millis(200));
    let pane = tmux.capture("pdo-it-typed").unwrap_or_default();
    assert!(!pane.contains("^M"), "nothing submitted: {pane:?}");
    assert_eq!(
        pane.matches("And log it.").count(),
        1,
        "the last line waits"
    );

    assert!(tmux.press_enter("pdo-it-typed"));
    assert!(wait_until(|| tmux
        .capture("pdo-it-typed")
        .unwrap_or_default()
        .contains("^M")));
}

/// A program that prints more than a screen, then writes each line it reads in
/// `got`; its pane scrolled up in copy mode, as the wheel leaves it.
fn scrolled_reader(tmux: &TmuxCli, name: &str, dir: &Path) {
    let script = "seq 1 220; while IFS= read -r line; do printf '%s\\n' \"$line\" >> got; done";
    tmux.new_session(name, dir, script, None).unwrap();
    assert!(wait_until(|| tmux
        .capture(name)
        .is_some_and(|pane| pane.contains("220"))));
    scroll_up(tmux, name);
}

/// Scroll ten lines up, through the bindings the wheel runs (`copy-mode -e`:
/// a page down to the end leaves the mode).
fn scroll_up(tmux: &TmuxCli, name: &str) {
    for args in [
        &["copy-mode", "-e", "-t", name][..],
        &["send-keys", "-t", name, "-X", "-N", "10", "scroll-up"],
    ] {
        let out = std::process::Command::new("tmux")
            .args(["-L", tmux.socket()])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    }
    assert_eq!(pane_in_mode(tmux, name), "1", "scrolled up");
}

fn pane_in_mode(tmux: &TmuxCli, name: &str) -> String {
    let out = std::process::Command::new("tmux")
        .args(["-L", tmux.socket(), "display", "-p", "-t", name])
        .arg("#{pane_in_mode}")
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn a_scrolled_session_leaves_copy_mode_and_any_other_is_left_alone() {
    let server = Server::new("copy-mode");
    let tmux = &server.0;
    let dir = tempfile::tempdir().unwrap();
    scrolled_reader(tmux, "pdo-it-scrolled", dir.path());

    tmux.leave_copy_mode("pdo-it-scrolled");
    assert_eq!(pane_in_mode(tmux, "pdo-it-scrolled"), "0");

    // Out of the mode, and on a session that is not there: nothing.
    tmux.leave_copy_mode("pdo-it-scrolled");
    tmux.leave_copy_mode("pdo-it-absent");
    tmux.send_keys("pdo-it-scrolled", "ok");
    assert!(wait_until(|| dir.path().join("got").exists()));
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("got")).unwrap(),
        "ok\n",
        "no key of its own reached the program"
    );
}

/// CORE-693: a session someone scrolled up reads what PDO writes in it whole,
/// once: in copy mode the keys are tmux commands (Space is a page down) and a
/// paste is dropped.
#[test]
fn text_written_in_a_scrolled_session_reaches_its_program_whole() {
    use pdo_harness::probes::Keystroke;
    const TEXT: &str = "Go on, please";
    type Write = fn(&TmuxCli, &str);
    let ways: [(&str, Write); 4] = [
        ("keys", |tmux, name| tmux.send_keys(name, TEXT)),
        ("paste", |tmux, name| tmux.paste(name, TEXT)),
        ("paste-enter", |tmux, name| {
            assert!(tmux.paste_without_enter(name, TEXT));
            // Scrolled again before the submit.
            scroll_up(tmux, name);
            assert!(tmux.press_enter(name));
        }),
        ("keystroke", |tmux, name| {
            assert!(tmux.send_keystroke(name, &Keystroke::Text(TEXT.into())));
            assert!(tmux.press_enter(name));
        }),
    ];
    let server = Server::new("scrolled");
    let tmux = &server.0;
    let mut wrong = Vec::new();
    for (way, write) in ways {
        let dir = tempfile::tempdir().unwrap();
        let name = format!("pdo-it-{way}");
        scrolled_reader(tmux, &name, dir.path());
        write(tmux, &name);
        let got = || std::fs::read_to_string(dir.path().join("got")).unwrap_or_default();
        if !wait_until(|| got() == format!("{TEXT}\n")) {
            wrong.push((way, got()));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// CORE-488: what a harness's input box holds is read off the real pane.
#[test]
fn the_input_a_pane_shows_is_read_through_the_profile() {
    let server = Server::new("read");
    let tmux = &server.0;
    let dir = tempfile::tempdir().unwrap();
    let rule = "─".repeat(40);
    let script = format!(
        "printf '%s\\n' '● Done.' '{rule}' '❯ Keep <b>30</b> days.' '  And log it.' '{rule}' '  ⏵⏵ bypass permissions on'; sleep 30"
    );
    tmux.new_session("pdo-it-read", dir.path(), &script, None)
        .unwrap();
    let profile = pdo_harness::registry::prompt_box();
    assert!(
        wait_until(|| tmux
            .capture("pdo-it-read")
            .and_then(|screen| profile.read(&screen))
            .is_some_and(
                |held| held.text == "Keep <b>30</b> days.\nAnd log it." && held.lines == 2
            )),
        "{:?}",
        tmux.capture("pdo-it-read")
    );
}

/// ADR-0050 §2: the environment a creation poses is the session's from its
/// first instant, read back by name, and inherited by its process.
#[test]
fn a_session_created_with_an_environment_holds_it_and_its_process_inherits_it() {
    let server = Server::new("env");
    let tmux = &server.0;
    let dir = tempfile::tempdir().unwrap();
    tmux.new_session_with_env(
        "pdo-it-env",
        dir.path(),
        "echo \"$PDO_ATTEMPT\" > seen; sleep 30",
        None,
        &[("PDO_ATTEMPT", "3")],
    )
    .unwrap();
    assert_eq!(
        tmux.session_env("pdo-it-env", "PDO_ATTEMPT").as_deref(),
        Some("3")
    );
    assert!(wait_until(|| std::fs::read_to_string(
        dir.path().join("seen")
    )
    .is_ok_and(|s| s == "3\n")));

    // A session created without it, or gone, holds nothing.
    tmux.new_session("pdo-it-plain", dir.path(), "sleep 30", None)
        .unwrap();
    assert_eq!(tmux.session_env("pdo-it-plain", "PDO_ATTEMPT"), None);
    assert_eq!(tmux.session_env("pdo-it-gone", "PDO_ATTEMPT"), None);
}

/// A creation refused on a live session of its name leaves what that
/// session wrote down (its closing time) alone.
#[test]
fn a_creation_over_a_live_session_keeps_its_end_markers() {
    let server = Server::new("markers");
    let tmux = &server.0;
    let dir = tempfile::tempdir().unwrap();
    tmux.new_session("pdo-it-marked", dir.path(), "sleep 30", None)
        .unwrap();
    let set = std::process::Command::new("tmux")
        .args([
            "-L",
            tmux.socket(),
            "set-option",
            "-g",
            "@pdo-closed-pdo-it-marked",
            "1700000000",
        ])
        .output()
        .unwrap();
    assert!(set.status.success());

    assert!(tmux
        .new_session("pdo-it-marked", dir.path(), "sleep 30", None)
        .is_err());

    assert_eq!(
        tmux.session_closed_at("pdo-it-marked"),
        Some(std::time::UNIX_EPOCH + Duration::from_secs(1_700_000_000)),
        "the live session's marker is kept"
    );
    // Once it is gone, a new session of that name starts afresh.
    tmux.kill("pdo-it-marked");
    tmux.new_session("pdo-it-marked", dir.path(), "sleep 30", None)
        .unwrap();
    assert_eq!(tmux.session_closed_at("pdo-it-marked"), None);
}

/// What a [`ClosingServer`] does once it received a `new-session`, before it
/// drops the connection.
#[derive(PartialEq)]
enum OnCreation {
    /// Its close is over: the next client starts a server of its own.
    StopListening,
    /// It never ends its close.
    KeepClosing,
    /// The session's script was read (it deletes its launch file), then the
    /// close goes on: whatever tmux answers, the session did start.
    ReadTheScript,
}

/// A tmux server that is closing: it accepts every client and drops it, to
/// which the real client answers `server exited unexpectedly`. It listens on
/// the socket file of `socket`, so the adapter reaches it as it would tmux.
struct ClosingServer {
    /// The launch file each `new-session` received named, in order.
    creations: Arc<Mutex<Vec<PathBuf>>>,
}

impl ClosingServer {
    /// `scratch` is any folder this process created: its owner is the uid in
    /// the name of tmux's folder.
    fn on_socket(socket: &str, scratch: &Path, on_creation: OnCreation) -> Self {
        let uid = std::fs::metadata(scratch).unwrap().uid();
        let dir = tmux_tmp().join(format!("tmux-{uid}"));
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)
            .unwrap();
        let listener = UnixListener::bind(dir.join(socket)).unwrap();
        let creations = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&creations);
        // Ends with the test's process when it never stops listening.
        std::thread::spawn(move || {
            while let Ok((mut client, _)) = listener.accept() {
                let Some(launch_file) = launch_file_of_a_creation(&mut client) else {
                    continue;
                };
                if on_creation == OnCreation::ReadTheScript {
                    std::fs::remove_file(&launch_file).unwrap();
                }
                seen.lock().unwrap().push(launch_file);
                if on_creation == OnCreation::StopListening {
                    // Before the client is dropped: its next attempt must not
                    // find this listener.
                    drop(listener);
                    return;
                }
            }
        });
        Self { creations }
    }

    fn creations(&self) -> Vec<PathBuf> {
        self.creations.lock().unwrap().clone()
    }
}

/// Read what a tmux client sends until its command is known: the launch file
/// its `new-session` names, `None` for any other command. The arguments travel
/// NUL-separated, so a name between two NULs is an argument, never a part of
/// the environment the client sends first.
fn launch_file_of_a_creation(client: &mut UnixStream) -> Option<PathBuf> {
    let has = |sent: &[u8], arg: &str| {
        let arg = format!("\0{arg}\0");
        sent.windows(arg.len()).any(|w| w == arg.as_bytes())
    };
    client
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let mut sent = Vec::new();
    let mut chunk = [0; 4096];
    loop {
        match client.read(&mut chunk) {
            Ok(n) if n > 0 => sent.extend_from_slice(&chunk[..n]),
            _ => return None,
        }
        if ["has-session", "set-option", "kill-server"]
            .iter()
            .any(|other| has(&sent, other))
        {
            return None;
        }
        if has(&sent, "new-session") {
            let text = String::from_utf8_lossy(&sent);
            let launch_file = text
                .split_once("\0exec bash '")
                .and_then(|(_, rest)| rest.split_once("'\0"));
            if let Some((path, _)) = launch_file {
                return Some(PathBuf::from(path));
            }
        }
    }
}

/// CORE-709: tmux exits with its last session, and the session of the next
/// node can reach that server while it closes. The creation goes past it, and
/// its script runs once.
#[test]
fn a_session_is_created_past_a_server_that_is_closing() {
    let server = Server::new("closing");
    let tmux = &server.0;
    let dir = tempfile::tempdir().unwrap();
    let closing = ClosingServer::on_socket(tmux.socket(), dir.path(), OnCreation::StopListening);

    tmux.new_session(
        "pdo-it-next",
        dir.path(),
        "echo ran >> runs; sleep 30",
        None,
    )
    .unwrap();

    assert_eq!(closing.creations().len(), 1, "the race was played");
    assert!(tmux.session_exists("pdo-it-next"));
    let runs = || std::fs::read_to_string(dir.path().join("runs")).unwrap_or_default();
    assert!(wait_until(|| !runs().is_empty()));
    assert_eq!(runs(), "ran\n");
}

/// The attempts are bounded: a server that never ends its close fails the
/// creation with tmux's own words, and the script's file does not stay.
#[test]
fn a_server_that_never_stops_closing_fails_the_creation() {
    let server = Server::new("closing-forever");
    let tmux = &server.0;
    let dir = tempfile::tempdir().unwrap();
    let closing = ClosingServer::on_socket(tmux.socket(), dir.path(), OnCreation::KeepClosing);

    let start = Instant::now();
    let err = tmux
        .new_session("pdo-it-never", dir.path(), "sleep 30", None)
        .unwrap_err()
        .to_string();
    let elapsed = start.elapsed();

    assert!(
        err.starts_with("tmux new-session failed:") && err.contains("server exited unexpectedly"),
        "{err}"
    );
    let creations = closing.creations();
    assert!(creations.len() > 1, "tried again: {creations:?}");
    assert!(
        elapsed >= Duration::from_secs(5) && elapsed < Duration::from_secs(20),
        "{elapsed:?}"
    );
    assert!(creations.iter().all(|file| !file.exists()));
}

/// A session whose script was read did start, whatever tmux answered: another
/// attempt could run its agent twice.
#[test]
fn a_session_whose_script_was_read_is_not_created_again() {
    let server = Server::new("closing-read");
    let tmux = &server.0;
    let dir = tempfile::tempdir().unwrap();
    let closing = ClosingServer::on_socket(tmux.socket(), dir.path(), OnCreation::ReadTheScript);

    let err = tmux
        .new_session("pdo-it-read-once", dir.path(), "sleep 30", None)
        .unwrap_err()
        .to_string();

    assert!(err.contains("server exited unexpectedly"), "{err}");
    assert_eq!(closing.creations().len(), 1);
}
