//! The Retour automatique part of the executor script ([`super::update_plan`]):
//! waiting for the restarted daemon to answer, (re)starting it on whatever
//! binary is in place, and the `rollback` function that puts the snapshot back.
//! Pure text, golden-tested through [`super::update_plan::render_update_script`].

use super::install::Supervision;
use super::update_plan::{dq, q, service_command, sh_quote, UpdatePlan};
use super::update_snapshot::UpdateSnapshot;

/// `wait_ready <seconds>`: wait for a readiness marker whose daemon is alive;
/// sets `READY` to the version it answers in. `sleep 0.1` ticks.
pub(crate) const WAIT_READY: &str = "wait_ready() {
  READY=
  n=0
  while [ \"$n\" -lt $(($1 * 10)) ]; do
    if [ -f \"$MARKER\" ]; then
      v=$(sed -n 's/.*\"version\":\"\\([^\"]*\\)\".*/\\1/p' \"$MARKER\")
      p=$(sed -n 's/.*\"pid\":\\([0-9][0-9]*\\).*/\\1/p' \"$MARKER\")
      if [ -n \"$v\" ] && [ -n \"$p\" ] && kill -0 \"$p\" 2>/dev/null; then READY=$v; return 0; fi
    fi
    sleep 0.1
    n=$((n+1))
  done
  return 1
}
";

/// How the update restarts a launchd job: the plist `service refresh` may
/// have rewritten is read again only when the job is booted out then in
/// again; `kickstart -k` would restart it on the plist loaded before.
pub(crate) const RELOAD_PLIST: bool = true;

/// The lines that (re)start the daemon on whatever binary is in place, from
/// the daemon's working dir; `$rc` is the restart's exit code. Unsupervised,
/// `NEW_PID` is the relaunched daemon. Under launchd, `reload_plist` boots
/// the job out and in again (the update), otherwise `kickstart -k` (the
/// rollback, whose `service install` has just bootstrapped the plist).
pub(crate) fn start_daemon(plan: &UpdatePlan, reload_plist: bool) -> String {
    let mut s = String::new();
    s.push_str("rm -f \"$MARKER\"\n");
    match plan.supervision {
        Supervision::Systemd => {
            s.push_str("say restart \"systemctl --user restart pdo\"\n");
            s.push_str("systemctl --user restart pdo\nrc=$?\n");
        }
        Supervision::Launchd if !reload_plist => {
            s.push_str("say restart \"launchctl kickstart -k gui/$(id -u)/com.pdo.daemon\"\n");
            s.push_str("launchctl kickstart -k \"gui/$(id -u)/com.pdo.daemon\"\nrc=$?\n");
        }
        Supervision::Launchd => {
            s.push_str(
                "say restart \"launchctl bootout + bootstrap gui/$(id -u)/com.pdo.daemon\"\n",
            );
            s.push_str("launchctl bootout \"gui/$(id -u)/com.pdo.daemon\" 2>/dev/null\n");
            s.push_str(
                "launchctl bootstrap \"gui/$(id -u)\" \"$HOME/Library/LaunchAgents/com.pdo.daemon.plist\"\nrc=$?\n",
            );
        }
        Supervision::None => {
            let argv: Vec<String> = plan.relaunch.iter().map(|a| sh_quote(a)).collect();
            s.push_str(&format!(
                "say restart \"{}\"\n",
                dq(&plan.relaunch.join(" "))
            ));
            // `setsid` when present (util-linux); otherwise a subshell in the
            // background is enough for a daemon whose parent — this script — ends.
            s.push_str(&format!(
                "if command -v setsid >/dev/null 2>&1; then setsid {argv} </dev/null >>{log} 2>&1 & NEW_PID=$!; else {argv} </dev/null >>{log} 2>&1 & NEW_PID=$!; fi\nrc=0\n",
                argv = argv.join(" "),
                log = q(&plan.log_path),
            ));
        }
    }
    s
}

/// Stop whatever daemon the marker names, and wait until it is gone.
const STOP_MARKED: &str = "if [ -f \"$MARKER\" ]; then stop_pid \"$(sed -n 's/.*\"pid\":\\([0-9][0-9]*\\).*/\\1/p' \"$MARKER\")\"; fi\n";

/// The lines that stop the daemon the update started, and wait until it is
/// gone, before files are copied back over it. `systemctl stop` is
/// synchronous and cancels the restart policy; launchd's `KeepAlive` would
/// relaunch a job merely killed, so the job is booted out (the restore
/// bootstraps it again through `service install`).
fn stop_new_daemon(plan: &UpdatePlan) -> String {
    match plan.supervision {
        Supervision::Systemd => format!("systemctl --user stop pdo\n{STOP_MARKED}"),
        Supervision::Launchd => {
            format!("launchctl bootout \"gui/$(id -u)/com.pdo.daemon\" 2>/dev/null\n{STOP_MARKED}")
        }
        Supervision::None => format!("stop_pid \"${{NEW_PID:-}}\"\n{STOP_MARKED}"),
    }
}

/// `stop_pid <pid>`: SIGTERM, wait up to 10 s, then SIGKILL.
pub(crate) const STOP_PID: &str = "stop_pid() {
  [ -n \"$1\" ] || return 0
  kill -TERM \"$1\" 2>/dev/null
  i=0
  while kill -0 \"$1\" 2>/dev/null && [ \"$i\" -lt 100 ]; do sleep 0.1; i=$((i+1)); done
  if kill -0 \"$1\" 2>/dev/null; then say stop \"pid $1 still alive, SIGKILL\"; kill -KILL \"$1\" 2>/dev/null; sleep 0.5; fi
}
";

/// `put_back <saved> <original>`: replace the file behind `original`, whose
/// links stay links. `cp -f` on the link itself would, behind Homebrew's
/// `bin/pdo` (a read-only file), delete the link and leave a plain file there.
/// The copy lands beside the file, then takes its place: never written into a
/// binary that may still run. `-p`: the saved mode, whatever the umask. No
/// `readlink -f`, absent from older macOS.
const PUT_BACK: &str = "put_back() {
  t=$2
  n=0
  while [ -L \"$t\" ]; do
    [ \"$n\" -lt 40 ] || return 1
    l=$(readlink \"$t\") || return 1
    case $l in /*) t=$l ;; *) t=$(dirname \"$t\")/$l ;; esac
    n=$((n+1))
  done
  cp -fp \"$1\" \"$t.restore\" && mv -f \"$t.restore\" \"$t\" && return 0
  rm -f \"$t.restore\"
  return 1
}
";

/// The `rollback <reason>` function, after the `put_back` it calls: stop the
/// new daemon, put the binary back and copy the databases back (dropping their
/// WAL and shared memory), let the restored binary write its own service unit
/// when supervised, restart, wait for the daemon to answer, record `failed` +
/// rolled back, exit 1.
pub(crate) fn rollback_function(plan: &UpdatePlan, snapshot: &UpdateSnapshot) -> String {
    let mut s = format!("{PUT_BACK}rollback() {{\n");
    s.push_str(&format!(
        "  say rollback \"binary {}, {}\"\n",
        dq(&plan.from_version),
        if snapshot.databases.len() == 1 {
            "1 database".to_string()
        } else {
            format!("{} databases", snapshot.databases.len())
        }
    ));
    for line in stop_new_daemon(plan).lines() {
        s.push_str(&format!("  {line}\n"));
    }
    s.push_str(&format!(
        "  put_back {} {} || say rollback \"cannot put the binary back\"\n",
        q(&snapshot.binary.saved),
        q(&snapshot.binary.original)
    ));
    for db in &snapshot.databases {
        let original = db.original.display().to_string();
        s.push_str(&format!(
            "  cp -f {} {} && rm -f {} {} || say rollback \"cannot put back {}\"\n",
            q(&db.saved),
            sh_quote(&original),
            sh_quote(&format!("{original}-wal")),
            sh_quote(&format!("{original}-shm")),
            dq(&original),
        ));
    }
    if plan.supervision != Supervision::None {
        // The unit the new binary wrote goes too: the restored binary writes
        // its own (and loads it again under launchd).
        s.push_str(&format!(
            "  cd {} && {} || say rollback \"service install failed\"\n",
            q(&plan.working_dir),
            service_command(plan, "install")
        ));
    }
    for line in start_daemon(plan, !RELOAD_PLIST).lines() {
        s.push_str(&format!("  {line}\n"));
    }
    s.push_str("  if [ \"$rc\" -eq 0 ] && wait_ready \"$TIMEOUT\"; then\n");
    s.push_str("    say verify \"daemon answers v$READY\"\n");
    s.push_str(
        "    record failed 1 \"$1 The previous version and its data were restored.\" true\n",
    );
    s.push_str("  else\n");
    s.push_str("    say verify \"no answer in $TIMEOUT s after the rollback\"\n");
    s.push_str(
        "    record failed 1 \"$1 The previous version and its data were restored, but the daemon did not answer: restart it by hand.\" true\n",
    );
    s.push_str("  fi\n");
    s.push_str("  say result \"failed (rolled back)\"\n");
    s.push_str("  exit 1\n}\n");
    s
}

/// `put_back` run by a real `sh` on real files. As root the read-only mode
/// protects nothing, and the case of Homebrew would pass whatever it does.
#[cfg(test)]
mod tests {
    use super::PUT_BACK;
    use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
    use std::os::unix::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    /// A folder with the snapshot's binary, `saved`, in `mode`.
    fn folder(mode: u32) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let saved = dir.path().join("saved");
        write(&saved, "old", mode);
        (dir, saved)
    }

    fn write(path: &Path, content: &str, mode: u32) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
        chmod(path, mode);
    }

    fn chmod(path: &Path, mode: u32) {
        std::fs::set_permissions(path, PermissionsExt::from_mode(mode)).unwrap();
    }

    fn mode(path: &Path) -> u32 {
        std::fs::symlink_metadata(path).unwrap().mode() & 0o777
    }

    /// Homebrew's layout: `bin/pdo`, a relative link to a read-only file.
    fn homebrew(dir: &Path) -> (PathBuf, PathBuf) {
        let file = dir.join("Cellar/pdo/2/bin/pdo");
        write(&file, "new", 0o555);
        let link = dir.join("bin/pdo");
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        symlink("../Cellar/pdo/2/bin/pdo", &link).unwrap();
        (link, file)
    }

    /// Run `put_back` as the executor does, under a umask that would show.
    fn put_back(saved: &Path, original: &Path) -> bool {
        put_back_after("", saved, original)
    }

    /// `put_back`, once the shell ran `setup`.
    fn put_back_after(setup: &str, saved: &Path, original: &Path) -> bool {
        Command::new("sh")
            .arg("-c")
            .arg(format!(
                "set -u\numask 077\n{PUT_BACK}{setup}\nput_back \"$1\" \"$2\""
            ))
            .arg("sh")
            .args([saved, original])
            .status()
            .unwrap()
            .success()
    }

    /// Every path under `dir` a restore left behind.
    fn leftovers(dir: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            if entry.file_type().unwrap().is_dir() {
                found.extend(leftovers(&entry.path()));
            } else if entry.path().to_string_lossy().ends_with(".restore") {
                found.push(entry.path());
            }
        }
        found
    }

    #[test]
    fn homebrews_link_stays_and_the_file_behind_it_is_restored() {
        let (dir, saved) = folder(0o555);
        let (link, file) = homebrew(dir.path());
        assert!(put_back(&saved, &link));
        assert_eq!(
            std::fs::read_link(&link).expect("still a link"),
            Path::new("../Cellar/pdo/2/bin/pdo")
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "old");
        assert_eq!(mode(&file), 0o555);
        assert!(leftovers(dir.path()).is_empty());
    }

    #[test]
    fn a_binary_that_still_runs_is_replaced_behind_its_link() {
        let (dir, saved) = folder(0o555);
        let (link, file) = homebrew(dir.path());
        chmod(&file, 0o755);
        std::fs::copy("/bin/sleep", &file).unwrap();
        chmod(&file, 0o555);
        // `sleep` may be one name of a binary that reads it from argv[0].
        let mut running = Command::new(&file).arg0("sleep").arg("60").spawn().unwrap();
        let restored = put_back(&saved, &link);
        let still_runs = running.try_wait().unwrap().is_none();
        running.kill().unwrap();
        running.wait().unwrap();
        assert!(still_runs, "the case under test");
        assert!(restored);
        assert!(link.is_symlink());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "old");
        assert_eq!(mode(&file), 0o555);
    }

    #[test]
    fn a_plain_binary_is_replaced_not_written_into() {
        let (dir, saved) = folder(0o755);
        let file = dir.path().join("a folder/pdo");
        write(&file, "new", 0o755);
        // Open, so that its inode cannot be given to the new file.
        let held = std::fs::File::open(&file).unwrap();
        assert!(put_back(&saved, &file));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "old");
        assert_eq!(mode(&file), 0o755);
        assert_ne!(
            std::fs::metadata(&file).unwrap().ino(),
            held.metadata().unwrap().ino()
        );
        assert!(leftovers(dir.path()).is_empty());
    }

    #[test]
    fn a_link_to_a_link_keeps_both() {
        let (dir, saved) = folder(0o555);
        let (link, file) = homebrew(dir.path());
        let outer = dir.path().join("local/pdo");
        std::fs::create_dir_all(outer.parent().unwrap()).unwrap();
        symlink(&link, &outer).unwrap();
        assert!(put_back(&saved, &outer));
        assert_eq!(std::fs::read_link(&outer).unwrap(), link);
        assert!(link.is_symlink());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "old");
    }

    #[test]
    fn a_link_to_nowhere_fails_and_leaves_nothing_behind() {
        let (dir, saved) = folder(0o555);
        let dangling = dir.path().join("dangling");
        symlink("gone/pdo", &dangling).unwrap();
        assert!(!put_back(&saved, &dangling));
        assert!(dangling.is_symlink());

        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        symlink("b", &a).unwrap();
        symlink("a", &b).unwrap();
        assert!(!put_back(&saved, &a), "a cycle ends");
        assert!(a.is_symlink() && b.is_symlink());

        // Nothing to copy: the file in place stays.
        let (missing, file) = (dir.path().join("missing"), dir.path().join("pdo"));
        write(&file, "new", 0o755);
        assert!(!put_back(&missing, &file));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
        assert!(leftovers(dir.path()).is_empty());
    }

    #[test]
    fn a_refused_replacement_removes_the_copy() {
        let (dir, saved) = folder(0o555);
        let (link, file) = homebrew(dir.path());
        assert!(!put_back_after("mv() { return 1; }", &saved, &link));
        assert!(link.is_symlink());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
        assert!(leftovers(dir.path()).is_empty());
    }
}
