//! Stage 3 of the test pyramid (ADR-0080): the run context over its real
//! adapters — the SQLite event store, git worktrees in a temporary repository,
//! tmux on a socket of its own — driven through its router or its use cases.
//! Moved from the legacy crate's in-crate tests with the code they test (#924,
//! #925).

mod buttons;
mod commands;
mod completion;
mod harness;
mod helpers;
mod manager_start;
mod reads;
mod rearm_sandbox;
mod recover_ended;
mod recover_refused;
mod reopen_dead;
mod spawn;
mod surfaces;
mod sweeps;
mod terminals;
