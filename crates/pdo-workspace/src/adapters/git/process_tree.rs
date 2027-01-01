//! Kill a process with everything it started, found by parentage: its process
//! group is the daemon's too.

/// Kill `root`, a child of this process not waited for yet, and its
/// descendants. Each is stopped before its children are listed: it can then
/// neither start another nor reap one, whose number would name another
/// process. A process whose parent had ended before is not found.
pub(super) fn kill(root: i32) {
    signal(root, libc::SIGSTOP);
    let mut tree = vec![root];
    loop {
        let found: Vec<i32> = processes()
            .into_iter()
            .filter(|(pid, parent)| tree.contains(parent) && !tree.contains(pid))
            .map(|(pid, _)| pid)
            .collect();
        if found.is_empty() {
            break;
        }
        for pid in found {
            signal(pid, libc::SIGSTOP);
            tree.push(pid);
        }
    }
    for pid in tree {
        signal(pid, libc::SIGKILL);
    }
}

fn signal(pid: i32, signal: libc::c_int) {
    // `0` and below name groups.
    if pid > 1 {
        // SAFETY: a plain system call.
        unsafe { libc::kill(pid, signal) };
    }
}

/// Every process, with its parent. Empty when they cannot be listed.
#[cfg(target_os = "linux")]
fn processes() -> Vec<(i32, i32)> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let pid = entry.file_name().to_str()?.parse().ok()?;
            // `<pid> (<name>) <state> <parent> …`: the name may hold anything.
            let stat = std::fs::read(entry.path().join("stat")).ok()?;
            let stat = String::from_utf8_lossy(&stat);
            let parent = stat.rsplit_once(')')?.1.split_whitespace().nth(1)?;
            Some((pid, parent.parse().ok()?))
        })
        .collect()
}

/// Every process, with its parent. Empty when they cannot be listed.
#[cfg(not(target_os = "linux"))]
fn processes() -> Vec<(i32, i32)> {
    let listed = std::process::Command::new("ps")
        .args(["-A", "-o", "pid=", "-o", "ppid="])
        .output();
    let Ok(listed) = listed else {
        return Vec::new();
    };
    String::from_utf8_lossy(&listed.stdout)
        .lines()
        .filter_map(|line| {
            let (pid, parent) = line.trim().split_once(' ')?;
            Some((pid.parse().ok()?, parent.trim().parse().ok()?))
        })
        .collect()
}
