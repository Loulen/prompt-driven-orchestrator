//! The **Run de session**: what an extension opens, relaunches, configures and
//! terminates is a Run of one agent ([`crate::domain::session_run`]). Its
//! creation is in `create_run::session`, the launch of its agent in
//! `node::spawn::session`; here, the gestures of its extension ([`gestures`]),
//! its end ([`settle`]), what a daemon that starts makes of it ([`restore`]),
//! who may read it ([`access`]), the Agent de support ([`support`]), and the session its extension reads, which
//! follows its log ([`book`]).

pub(crate) mod access;
pub mod book;
pub(crate) mod conversation;
mod gestures;
mod restore;
mod settle;
mod support;
