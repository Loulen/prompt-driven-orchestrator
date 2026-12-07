//! What a Source publishes, taken from its index, and what of it fits this
//! instance.

use std::collections::BTreeMap;

use pdo_extension_api::{accepts_contract, ContractVersion, OldSide};

use super::index::{numbers, Adds, ExtensionEntry, File, Index};
use super::view::{Incompatibility, IncompatibilityKind};

/// One version of one extension, as the index lists it.
#[derive(Debug, Clone)]
pub struct Published {
    pub id: String,
    pub name: String,
    pub description: String,
    /// The full address of the extension's README.
    pub readme: Option<String>,
    pub version: String,
    pub contract: String,
    pub hooks: Vec<String>,
    pub adds: Adds,
    pub published_at: Option<String>,
    pub ui: File,
    pub executables: BTreeMap<String, File>,
}

impl Published {
    /// What the screen lists before an install, until the core writes the
    /// Pouvoirs déclarés itself: the hooks the version declares, then what it
    /// adds.
    pub fn declared_lines(&self) -> Vec<String> {
        let adds = &self.adds;
        let groups: [(&str, &Vec<String>); 5] = [
            ("screen", &adds.screens),
            ("settings page", &adds.settings_pages),
            ("command", &adds.commands),
            ("web address", &adds.web_addresses),
            ("skill", &adds.skills),
        ];
        self.hooks
            .iter()
            .map(|hook| format!("hook {hook}"))
            .chain(
                groups
                    .into_iter()
                    .flat_map(|(kind, names)| names.iter().map(move |n| format!("{kind} {n}"))),
            )
            .collect()
    }
}

/// Everything one Source publishes: per extension id, its versions newest first.
#[derive(Debug, Clone, Default)]
pub struct Catalogue {
    pub extensions: BTreeMap<String, Vec<Published>>,
}

impl Catalogue {
    /// The catalogue of a validated `index`.
    pub fn from_index(index: Index) -> Self {
        let mut catalogue = Catalogue::default();
        for ExtensionEntry {
            id,
            name,
            description,
            readme,
            versions,
        } in index.extensions
        {
            let mut published: Vec<Published> = versions
                .into_iter()
                .map(|v| Published {
                    id: id.clone(),
                    name: name.clone(),
                    description: description.clone(),
                    readme: readme.clone(),
                    version: v.version,
                    contract: v.contract,
                    hooks: v.hooks,
                    adds: v.adds,
                    published_at: v.published_at,
                    ui: v.ui,
                    executables: v.executables,
                })
                .collect();
            // Stable: equal numbers (or unreadable ones) keep the index order.
            published.sort_by_key(|p| std::cmp::Reverse(numbers(&p.version)));
            catalogue.extensions.insert(id, published);
        }
        catalogue
    }
}

/// The platform this PDO runs on, as a Release names its executables.
pub fn current_target() -> Option<&'static str> {
    Some(match (std::env::consts::ARCH, std::env::consts::OS) {
        ("x86_64", "linux") => "x86_64-unknown-linux-gnu",
        ("aarch64", "linux") => "aarch64-unknown-linux-gnu",
        ("x86_64", "macos") => "x86_64-apple-darwin",
        ("aarch64", "macos") => "aarch64-apple-darwin",
        _ => return None,
    })
}

/// What of this instance a version has to fit.
pub struct Instance<'a> {
    pub target: Option<&'a str>,
    /// Ids that are extensions compiled into this PDO.
    pub is_compiled: &'a dyn Fn(&str) -> bool,
    /// Ids that are words of `pdo ext`.
    pub is_reserved: &'a dyn Fn(&str) -> bool,
}

/// Why `published` cannot be installed here, if it cannot: the first of the id
/// (compiled or reserved), the contract, the platform.
pub fn incompatibility(published: &Published, instance: &Instance) -> Option<Incompatibility> {
    let id = &published.id;
    if (instance.is_compiled)(id) {
        return Some(Incompatibility {
            kind: IncompatibilityKind::Compiled,
            short: "Compiled in this PDO".into(),
            reason: format!("`{id}` is already an extension compiled into this PDO"),
        });
    }
    if (instance.is_reserved)(id) {
        return Some(Incompatibility {
            kind: IncompatibilityKind::Reserved,
            short: "Reserved name".into(),
            reason: format!("`{id}` is a command of `pdo ext`: it cannot name an extension"),
        });
    }
    if let Some(contract) = contract_problem(published) {
        return Some(contract);
    }
    match instance.target {
        Some(target) if published.executables.contains_key(target) => None,
        Some(target) => Some(no_build(format!(
            "this release has no executable for {target}, the platform of this PDO"
        ))),
        None => Some(no_build(
            "PDO publishes no executable for the platform of this instance".into(),
        )),
    }
}

fn no_build(reason: String) -> Incompatibility {
    Incompatibility {
        kind: IncompatibilityKind::Platform,
        short: "No build for this platform".into(),
        reason,
    }
}

fn contract_problem(published: &Published) -> Option<Incompatibility> {
    let built_for = match published.contract.parse::<ContractVersion>() {
        Ok(version) => version,
        Err(unreadable) => {
            return Some(Incompatibility {
                kind: IncompatibilityKind::Contract,
                short: "Unreadable contract".into(),
                reason: format!("it declares an unreadable contract: {unreadable}"),
            })
        }
    };
    let refusal = accepts_contract(built_for).err()?;
    let short = match refusal.side {
        OldSide::Pdo => "Built for a newer PDO",
        OldSide::Extension => "Built for an older PDO",
    };
    Some(Incompatibility {
        kind: IncompatibilityKind::Contract,
        short: short.into(),
        reason: refusal.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdo_extension_api::CONTRACT_VERSION;

    const LINUX: &str = "x86_64-unknown-linux-gnu";

    fn file() -> File {
        File {
            url: "https://files.example.org/x".into(),
            sha256: "b".repeat(64),
            size: 1,
        }
    }

    fn published(id: &str, version: &str, contract: &str, targets: &[&str]) -> Published {
        Published {
            id: id.into(),
            name: id.into(),
            description: String::new(),
            readme: None,
            version: version.into(),
            contract: contract.into(),
            hooks: Vec::new(),
            adds: Adds::default(),
            published_at: None,
            ui: file(),
            executables: targets.iter().map(|t| (t.to_string(), file())).collect(),
        }
    }

    fn instance<'a>(
        compiled: &'a dyn Fn(&str) -> bool,
        reserved: &'a dyn Fn(&str) -> bool,
    ) -> Instance<'a> {
        Instance {
            target: Some(LINUX),
            is_compiled: compiled,
            is_reserved: reserved,
        }
    }

    #[test]
    fn a_version_that_fits_has_no_incompatibility() {
        let p = published("demo", "1.0.0", &CONTRACT_VERSION.to_string(), &[LINUX]);
        assert!(incompatibility(&p, &instance(&|_| false, &|_| false)).is_none());
    }

    #[test]
    fn each_reason_is_named() {
        let none = |_: &str| false;
        let current = CONTRACT_VERSION.to_string();
        let platform = published("demo", "1.0.0", &current, &["aarch64-apple-darwin"]);
        let found = incompatibility(&platform, &instance(&none, &none)).unwrap();
        assert_eq!(found.kind, IncompatibilityKind::Platform);
        assert_eq!(found.short, "No build for this platform");

        let old = published("demo", "1.0.0", "0.0", &[LINUX]);
        let found = incompatibility(&old, &instance(&none, &none)).unwrap();
        assert_eq!(found.short, "Built for an older PDO");

        let new = published("demo", "1.0.0", "99.0", &[LINUX]);
        let found = incompatibility(&new, &instance(&none, &none)).unwrap();
        assert_eq!(found.short, "Built for a newer PDO");

        let p = published("demo", "1.0.0", &current, &[LINUX]);
        let found = incompatibility(&p, &instance(&|id| id == "demo", &none)).unwrap();
        assert_eq!(found.kind, IncompatibilityKind::Compiled);
        let found = incompatibility(&p, &instance(&none, &|id| id == "demo")).unwrap();
        assert_eq!(found.kind, IncompatibilityKind::Reserved);
    }

    #[test]
    fn an_index_lists_several_extensions_with_their_own_versions_newest_first() {
        let index = Index::parse(
            super::super::index::tests::json("a", &["0.1.0", "0.10.0", "0.9.0"]).as_bytes(),
            false,
        )
        .unwrap();
        let catalogue = Catalogue::from_index(index);
        let versions: Vec<&str> = catalogue.extensions["a"]
            .iter()
            .map(|p| p.version.as_str())
            .collect();
        assert_eq!(versions, ["0.10.0", "0.9.0", "0.1.0"]);
    }
}
