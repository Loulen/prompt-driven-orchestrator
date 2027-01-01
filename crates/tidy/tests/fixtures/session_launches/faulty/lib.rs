//! Every way to open a session outside a Run that the check must catch.

use pdo_session::application::launch::spawn_hosted;
use pdo_session::application::{
    hosted::{Hosted, HostedStore},
    launch,
    ports::Tmux,
};

fn hold(tmux: &dyn Tmux) {
    tmux.new_session("pdo-hosted-1", dir, script, None);
    tmux.new_session_with_env("pdo-hosted-1", dir, script, None, &[]);
    launch::spawn(tmux, launched);
    super::launch::resume(tmux, resumed);
    Command::new("tmux").args(["new-session", "-d"]);
}

use crate::application::{ports, sweep};
use crate::application::{launch as start, ports::Tmux};
