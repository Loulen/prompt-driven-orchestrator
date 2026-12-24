//! The CLI of the platform context: `pdo page` (a client of the daemon's
//! `/pages`), `pdo audit` (its journal), `pdo bug-report` (the Destinations de
//! bug report), `pdo update` (its version check and
//! update), `pdo service` (runs on the host, no daemon involved), and
//! [`daemon`], the client every operator command of the other contexts
//! reaches the daemon with.

mod audit;
mod bank;
mod bug_report;
pub mod daemon;
mod page;
mod service;
mod text;
mod update;

use std::net::IpAddr;
use std::path::PathBuf;

use clap::Subcommand;

pub use audit::{run_audit, AuditArgs};
pub use bug_report::{run_bug_report, BugReportAction};
pub use page::run_page;
pub use service::run_service;
pub use update::{run_update, UpdateAction};

use crate::domain::service_unit::DEFAULT_PORT;

#[derive(Subcommand, Debug)]
pub enum PageAction {
    /// Bind a name to a directory and serve it under `/pages/<name>/`, or
    /// to the port of an app (`--port`) and serve it at its own origin,
    /// `<name>.<Pages domain>`.
    Mount {
        name: String,
        #[arg(required_unless_present = "port")]
        directory: Option<PathBuf>,
        /// The port an app listens on, in loopback of this machine: the app
        /// is served, in HTTP and WebSocket, at the root of
        /// `<name>.<Pages domain>`. The name is then a DNS label.
        #[arg(long, conflicts_with = "directory")]
        port: Option<u16>,
        /// A reading guide (YAML or JSON) shown beside the page in PDO: a list of `{title, text, link}`.
        ///
        /// Each entry has a `title` (required), a `text` (optional, what to
        /// look at there) and a `link` (required). A link leads into PDO:
        /// `#/runs/<run>`, `#/runs/<run>/nodes/<node>`,
        /// `#/runs/<run>/nodes/<node>/iter/<n>`,
        /// `#/runs/<run>/nodes/<node>/artifacts/<port>`,
        /// `/runs/<run>/review?file=<path>`, `#/ext/<extension>/...`. Or into
        /// the page: `#anchor`; `#/route`, a route of the page's own app
        /// (`#/administration/roles`); a relative path with an optional
        /// `?query#hash` (`sub/b.html#x`; `./?x=1` opens the index with that
        /// query); for a port mount only, a path from the app's root
        /// (`/login`).
        ///
        /// Example:
        ///
        ///   - title: Start here
        ///     text: The chosen option.
        ///     link: '#/administration/roles'
        ///   - title: The Run
        ///     link: '#/runs/<run>'
        #[arg(long, value_name = "FILE", verbatim_doc_comment)]
        guide: Option<PathBuf>,
        /// The Project the page goes in (its id): its Members read it. Without
        /// it, the page is in no Project. A node's page is always in the
        /// Project of its Run.
        #[arg(long, value_name = "PROJECT_ID")]
        project: Option<String>,
        /// Replace the page mounted under this name, in one call: the page
        /// never answers 404 in between. Allowed to whoever may unmount it;
        /// without `--project`, it stays in its Project. A name not mounted
        /// yet mounts as without it.
        #[arg(long)]
        replace: bool,
    },
    /// List the page mounts you may read.
    List,
    /// Remove a page mount: yours, or one you may unmount in its Project.
    Unmount { name: String },
}

#[derive(Subcommand, Debug)]
pub enum ServiceAction {
    /// Generate + enable the service unit so the daemon starts at boot / survives logout.
    Install {
        /// Address the service daemon listens on. Omit to keep the default.
        #[arg(long)]
        bind: Option<IpAddr>,
        #[arg(short, long, env = "PDO_PORT", default_value_t = DEFAULT_PORT)]
        port: u16,
        /// Print the unit file + the exact commands, make NO changes. Still
        /// probes the port so the conflict guard is visible, but performs zero
        /// writes and runs no `systemctl`.
        #[arg(long)]
        dry_run: bool,
    },
    /// Rewrite the installed service unit only if the binary in place renders it
    /// differently (then `daemon-reload` under systemd). Never probes the port,
    /// never enables nor creates a unit: what the one-click Update runs.
    Refresh {
        /// Address the service daemon listens on. Omit to keep the default.
        #[arg(long)]
        bind: Option<IpAddr>,
        #[arg(short, long, env = "PDO_PORT", default_value_t = DEFAULT_PORT)]
        port: u16,
        /// Print `unchanged` or the diff of the unit, make NO changes.
        #[arg(long)]
        dry_run: bool,
    },
    /// Stop, disable, and remove the service unit.
    Uninstall,
    /// Show the service unit's status (`systemctl --user status pdo` / launchd equivalent).
    Status,
}
