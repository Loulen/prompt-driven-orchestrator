//! The session context's pure rules: no tmux, no filesystem, no HTTP.

pub mod copy_mode;
pub mod declared_wait;
pub mod hosted;
mod hosted_relaunch;
pub mod hosted_target;
pub mod input_signal;
pub mod launch;
pub mod names;
pub mod pane;
pub mod proposed_answers;
pub mod pty_protocol;
pub mod question_banner;
pub mod reaper;
pub mod secret_request;
pub mod set_aside;
pub mod settings;
pub mod shared_terminal;
pub mod support;
pub mod support_idle;
pub mod support_run;
pub mod support_sources;
pub mod workplace;
