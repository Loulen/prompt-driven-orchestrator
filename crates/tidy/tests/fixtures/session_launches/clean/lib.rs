//! Names that look like an opening and are none.

use pdo_session::application::{hosted::Hosted, ports::Tmux};
use pdo_session::domain::launch::SessionTail;

/// Never `tmux.new_session(…)` here, nor `application::launch`.
fn ends(tmux: &dyn Tmux) {
    // "new-session" in a comment opens nothing.
    let renew_session = tmux.session_exists("new_session");
    launch(renew_session);
}

#[cfg(test)]
mod tests {
    fn fake() {
        tmux.new_session("pdo-x", dir, script, None);
        Command::new("tmux").args(["new-session", "-d"]);
    }
}
