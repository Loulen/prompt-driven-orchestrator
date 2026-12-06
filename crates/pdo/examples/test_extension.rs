//! The internal test extension, built as an **installed extension**: the same
//! `TestExtension` the suite compiles into its daemons, behind the kit's
//! one-line `main` (CORE-452). `tests/extension_installed.rs` installs this
//! executable into a daemon and replays the assertions of the compiled mode on
//! it.
//!
//! ```sh
//! cargo build -p pdo-daemon --example test_extension
//! mkdir -p /tmp/test-extension && cp target/debug/examples/test_extension /tmp/test-extension/extension
//! pdo ext install --file /tmp/test-extension
//! ```
//!
//! (`make example-extension DIR=<dir>` does the three steps' first two.) Its
//! hooks cross the channel (CORE-454), declared by `#[extension]` on the
//! `TestExtension` block, with its command line, its skills and the whole Host
//! (CORE-455). Over
//! HTTP, `POST /ext/test/refusal {"refuse": "project:create"}` makes it refuse
//! that Operation, and `GET /ext/test/events` shows what it received.
#![allow(dead_code, unused_imports)]

#[path = "../tests/test_extension/mod.rs"]
mod test_extension;

fn main() -> std::process::ExitCode {
    let (extension, _control) =
        test_extension::TestExtension::new(test_extension::Refusal::Nothing);
    pdo_extension_kit::run(extension)
}
