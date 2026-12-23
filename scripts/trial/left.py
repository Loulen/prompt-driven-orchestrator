# Trial only: note the processes a test's Runner started that still run once
# the test cleaned up, with their command, in $TRIAL_LEFT.
import sys, pathlib
root = pathlib.Path(sys.argv[1]) / "crates/pdo/tests/test_extension"
p = root / "runners.rs"
s = p.read_text()
old = "        remove_sockets_once_dead(&setup.tmux_tmpdir, &sockets);\n    }\n"
assert s.count(old) == 1
s = s.replace(old, "        remove_sockets_once_dead(&setup.tmux_tmpdir, &sockets);\n        reaper::note_left();\n    }\n")
p.write_text(s)
p = root / "reaper.rs"
s = p.read_text()
s += '''
#[cfg(target_os = "linux")]
pub fn note_left() {
    use std::io::Write;
    let Ok(file) = std::env::var("TRIAL_LEFT") else { return };
    let me = owner_tag();
    let test = std::thread::current().name().unwrap_or("?").to_string();
    for pid in pids() {
        if owner_of(pid).is_some_and(|owner| owner == me) {
            let read = |what: &str| {
                String::from_utf8_lossy(&std::fs::read(format!("/proc/{pid}/{what}")).unwrap_or_default())
                    .replace('\\0', " ")
            };
            let err = std::fs::read_link(format!("/proc/{pid}/fd/2")).unwrap_or_default();
            let line = format!("{test} | {} | fd2 {}\\n", read("cmdline").chars().take(200).collect::<String>(), err.display());
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&file) {
                let _ = f.write_all(line.as_bytes());
            }
        }
    }
}
'''
p.write_text(s)
