//! The liveness sweep: dead sessions, turn ends, idle agents. A transition of
//! the daemon, which never asks the Autorisation d'opération (D10).

mod assess;
mod death_probe;
pub mod detector;
mod diagnostics;
mod restart_race;
pub mod runner_death;
pub mod sweep;
mod turn_end_wait;
mod turn_resume;

#[cfg(test)]
mod tests;
