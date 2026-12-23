//! What the machine that hosts a session tells of itself when that session is
//! found dead (#234): its free memory and swap, and whether its tmux server
//! lives. The machine is the session's own: a provided Runner reads them on
//! its machine and sends them (runner contract revision 6); the daemon never
//! puts its own in their place.

use serde::{Deserialize, Serialize};

/// The diagnostics of one machine. Every field is best-effort: `None` means
/// the read could not run, never a confirmed negative.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostDiagnostics {
    /// `MemAvailable` from `/proc/meminfo`, in KiB.
    #[serde(default)]
    pub mem_available_kb: Option<u64>,
    /// `SwapFree` from `/proc/meminfo`, in KiB.
    #[serde(default)]
    pub swap_free_kb: Option<u64>,
    /// Whether its tmux server answers: `Some(false)` when the whole server
    /// is gone (every session under it died at once).
    #[serde(default)]
    pub tmux_server_alive: Option<bool>,
}

impl HostDiagnostics {
    /// The diagnostics read from `meminfo` (the contents of `/proc/meminfo`)
    /// and the state of the tmux server.
    pub fn read(meminfo: Option<&str>, tmux_server_alive: Option<bool>) -> Self {
        let (mem_available_kb, swap_free_kb) = meminfo.map(parse_meminfo).unwrap_or((None, None));
        Self {
            mem_available_kb,
            swap_free_kb,
            tmux_server_alive,
        }
    }

    /// The words a cause of death says them with, `None` when nothing was
    /// read: `memory available 812 MiB, swap free 0 MiB, tmux server alive`.
    pub fn summary(&self) -> Option<String> {
        let mib = |kb: u64| kb / 1024;
        let mut parts = Vec::new();
        if let Some(kb) = self.mem_available_kb {
            parts.push(format!("memory available {} MiB", mib(kb)));
        }
        if let Some(kb) = self.swap_free_kb {
            parts.push(format!("swap free {} MiB", mib(kb)));
        }
        match self.tmux_server_alive {
            Some(true) => parts.push("tmux server alive".into()),
            Some(false) => parts.push("tmux server gone".into()),
            None => {}
        }
        (!parts.is_empty()).then(|| parts.join(", "))
    }
}

/// Parse the contents of `/proc/meminfo`, returning `(MemAvailable, SwapFree)`
/// in KiB. Either is `None` when its line is absent or unparseable.
pub fn parse_meminfo(contents: &str) -> (Option<u64>, Option<u64>) {
    // Lines look like `MemAvailable:    1234 kB`; take the first numeric token
    // after the `<key>:` prefix. The trailing `:` keeps `MemAvailable` from
    // matching `MemFree`/`MemTotal` and `SwapFree` from matching `SwapTotal`.
    let field = |key: &str| -> Option<u64> {
        contents.lines().find_map(|line| {
            let rest = line.strip_prefix(key)?;
            rest.split_whitespace().next()?.parse().ok()
        })
    };
    (field("MemAvailable:"), field("SwapFree:"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MEMINFO: &str = "MemTotal:  16000000 kB\nMemFree:  100 kB\nMemAvailable:  831488 kB\nSwapTotal:  2048 kB\nSwapFree:  0 kB\n";

    #[test]
    fn the_memory_and_the_swap_are_read_from_meminfo() {
        assert_eq!(parse_meminfo(MEMINFO), (Some(831_488), Some(0)));
        assert_eq!(parse_meminfo("MemTotal: 1 kB\n"), (None, None));
        let unreadable = "MemAvailable: notanumber kB\nSwapFree:\n";
        assert_eq!(parse_meminfo(unreadable), (None, None));
    }

    #[test]
    fn a_summary_says_what_was_read_and_nothing_else() {
        let read = HostDiagnostics::read(Some(MEMINFO), Some(true));
        assert_eq!(
            read.summary().as_deref(),
            Some("memory available 812 MiB, swap free 0 MiB, tmux server alive")
        );
        let gone = HostDiagnostics::read(None, Some(false));
        assert_eq!(gone.summary().as_deref(), Some("tmux server gone"));
        assert_eq!(HostDiagnostics::default().summary(), None);
    }

    #[test]
    fn a_peer_that_sends_nothing_reads_as_unknown() {
        let read: HostDiagnostics = serde_json::from_str("{}").unwrap();
        assert_eq!(read, HostDiagnostics::default());
    }
}
