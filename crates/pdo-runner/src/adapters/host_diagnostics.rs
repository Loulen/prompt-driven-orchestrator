//! The diagnostics of the machine this process runs on: its memory and swap
//! read from `/proc/meminfo`, its tmux server as the caller probed it.

use crate::domain::contract::HostDiagnostics;

/// What this machine tells of itself now, with `tmux_server_alive` as its
/// tmux server answered. A read that fails leaves its fields unknown.
pub fn of_this_machine(tmux_server_alive: Option<bool>) -> HostDiagnostics {
    let meminfo = std::fs::read_to_string("/proc/meminfo").ok();
    HostDiagnostics::read(meminfo.as_deref(), tmux_server_alive)
}
