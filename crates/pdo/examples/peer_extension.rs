//! An interop peer of the internal test extension, built as an **installed
//! extension** (CORE-455): the same `Peer` the suite compiles into its
//! daemons, behind the kit's one-line `main`. Its id is the environment
//! variable `PDO_TEST_PEER` (`a` by default), so one executable plays any of
//! the peers.
#![allow(dead_code, unused_imports)]

#[path = "../tests/test_extension/interop.rs"]
mod interop;

fn main() -> std::process::ExitCode {
    let id = std::env::var("PDO_TEST_PEER").unwrap_or_else(|_| "a".to_string());
    let (peer, _control) = interop::Peer::new(Box::leak(id.into_boxed_str()));
    pdo_extension_kit::run(peer)
}
