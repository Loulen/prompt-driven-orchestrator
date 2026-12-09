//! The Marketplace (CORE-456): the Sources d'extensions an Administrator adds,
//! what their index publishes, whether each version fits this instance, and
//! the install of one.
//!
//! - `address.rs`: what a Source is (`owner/name` or an https address).
//! - `sources.rs`: the Sources and the tokens of the private ones.
//! - `client.rs`: reading an index, a README, a file; the token goes to the
//!   host of the index only.
//! - `index.rs`, `catalogue.rs`: the Index de Source, read and validated, and
//!   Compatibilité.
//! - `service.rs`, `listing.rs`, `install.rs`: [`Marketplace`], which the HTTP layer
//!   (`http.rs`) calls: the Sources, what they publish, the install through [`ExtensionSupervisor`](crate::installed::ExtensionSupervisor).

mod address;
mod catalogue;
mod client;
mod error;
mod index;
use std::path::PathBuf;

pub(crate) mod http;
mod install;
mod listing;
mod service;
mod sources;
mod switch;
pub mod view;

pub use service::Marketplace;

/// The Sources par défaut of PDO: what a Distribution lists when it declares
/// none (`Config::with_default_sources`).
pub const DEFAULT_SOURCES: &[&str] = &["Loulen/pdo-extensions"];

/// `defaults` as the Sources they name (`owner/name` or an https address),
/// written as an added Source is, without the duplicates. `Err` names the
/// first that is not a Source.
pub fn check_default_sources(defaults: &[String]) -> Result<Vec<String>, String> {
    let mut checked: Vec<String> = Vec::new();
    for default in defaults {
        let source = address::SourceAddress::parse(default)
            .map_err(|e| format!("the default extension Source `{default}` is refused: {e}"))?
            .canonical();
        if !checked.iter().any(|c| c.eq_ignore_ascii_case(&source)) {
            checked.push(source);
        }
    }
    Ok(checked)
}

/// Where the Sources d'extensions and the tokens of the private ones are
/// kept: `.pdo/extension-sources`, apart from the executables and the data.
fn sources_root_of(home_root: Option<&std::path::Path>, repo_root: &std::path::Path) -> PathBuf {
    home_root
        .unwrap_or(repo_root)
        .join(".pdo")
        .join("extension-sources")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdo_lists_its_public_repository_by_default() {
        let pdo: Vec<String> = DEFAULT_SOURCES.iter().map(|s| s.to_string()).collect();
        assert_eq!(check_default_sources(&pdo).unwrap(), pdo);
    }

    #[test]
    fn default_sources_are_written_as_added_ones_once_each() {
        let given = [
            "https://github.com/acme/tools",
            "acme/tools",
            "https://mirror.test/index.json",
        ]
        .map(String::from);
        assert_eq!(
            check_default_sources(&given).unwrap(),
            ["acme/tools", "https://mirror.test/index.json"]
        );
        let refused = check_default_sources(&["ftp://x".to_string()]).unwrap_err();
        assert!(refused.contains("`ftp://x`"), "{refused}");
    }
}
