//! The extensions installed while the daemon runs (CORE-452, ADR draft « une
//! extension installée tourne dans son propre process »).
//!
//! An installed extension is an executable the daemon starts, one process per
//! extension, over a private Canal d'extension. The pieces, each a seam the
//! next tickets build on:
//!
//! - [`ExtensionSupervisor`] (`supervisor.rs`): install from a file, start,
//!   handshake, restart, remove, start again at boot. It registers a
//!   [`RemoteExtension`] (`proxy.rs`) in the live registry of `pdo-kernel`
//!   ([`Extensions::add`](pdo_kernel::extension_host::Extensions::add)).
//! - the channel (`channel.rs`, the types in
//!   [`pdo_extension_api::channel`]): sockets in a private folder, the
//!   listener handed to the process, an HTTP request over a Unix socket.
//! - the relay (`relay.rs`): `/ext/<id>/…` resolved on each request.
//! - the host endpoint (`host_endpoint.rs`): the extension -> daemon
//!   direction, a caller named by its secret.
//! - the gestures over HTTP (`http.rs`) and the state they persist
//!   (`store.rs`).

mod channel;
mod gestures;
mod host_calls;
mod host_endpoint;
pub(crate) mod http;
mod launch;
mod proxy;
mod refusal;
pub(crate) mod relay;
mod skill_bank;
mod store;
mod supervisor;
mod view;
mod wire;

pub(crate) use skill_bank::seed_provided;
pub use skill_bank::SqliteSkillBank;
pub use supervisor::ExtensionSupervisor;
