//! The reads taken the moment a node's session is found dead: the tmux
//! server and the memory of the machine that hosted it (its Runner's), the
//! sessions that died with it. Shaped into the event payload by
//! [`stale_detector::SessionDeathDiagnostics`].

use crate::application::stale::detector as stale_detector;

/// Gather best-effort diagnostic context the moment a node session is found dead.
/// The session probes and the machine's diagnostics are the Runner's (CORE-387,
/// CORE-506): a provided Runner's machine, never the daemon's; the pure shaping into the event payload is
/// [`stale_detector::SessionDeathDiagnostics`]. The most discriminating fact is
/// `tmux_server_alive`: a dead server means the whole socket collapsed and every
/// session under it died at once, rather than this one node dying in isolation.
pub(super) fn gather_session_death_diagnostics(
    sessions: &dyn pdo_runner::application::sessions::Sessions,
    run_id: &str,
    node_id: &str,
    iter: i64,
    running: &[(String, i64)],
) -> stale_detector::SessionDeathDiagnostics {
    let host = sessions.host_diagnostics(&pdo_session::domain::names::node_session_name(
        run_id, node_id, iter,
    ));

    let correlated_deaths =
        stale_detector::count_correlated_deaths(running, (node_id, iter), |id, it| {
            let s = pdo_session::domain::names::node_session_name(run_id, id, it);
            !sessions.session_alive(&s)
        });

    stale_detector::SessionDeathDiagnostics {
        tmux_server_alive: host.tmux_server_alive,
        mem_available_kb: host.mem_available_kb,
        swap_free_kb: host.swap_free_kb,
        correlated_deaths,
        // Filled by `assess_node` after this impure gather; this function does the
        // tmux/proc reads only.
        harness_error: None,
    }
}
