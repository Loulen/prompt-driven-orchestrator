//! The use cases of the review, over its ports.
//!
//! The reads — a Run's raw diff ([`run_diff`]), its structured diff
//! ([`structured_diff`]), its comments ([`list_comments`]) — and the gestures
//! on the comments: send a batch ([`send_comments`]), or send it again,
//! followed to the manager ([`delivery`]), reply ([`reply`]), resolve or
//! reopen ([`decide`]). Every gesture receives the Acteur
//! `identify` set and asks the Autorisation d'opération before it reads the
//! Run ([`operations`]).

mod announcements;
mod comment_events;
pub mod decide;
pub mod delivery;
pub mod failure;
pub mod list_comments;
pub mod operations;
pub mod ports;
pub mod reply;
pub(crate) mod repo;
pub mod repos;
pub mod review;
pub mod run_diff;
pub mod send_comments;
mod sending_turns;
pub mod structured_diff;
