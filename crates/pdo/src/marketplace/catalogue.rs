//! What a Source publishes, assembled from its Releases, and what of it fits
//! this instance.

use std::collections::BTreeMap;

use pdo_extension_api::{Manifest, API_VERSION};
use pdo_kernel::registration::{check_manifests, RegistrationError};

use super::github::{Asset, Release};
use super::manifest::{numbers, ReleaseManifest};
use super::view::{Incompatibility, IncompatibilityKind};

/// One version of one extension, with the assets of the Release it comes from.
#[derive(Debug, Clone)]
pub struct Published {
    pub manifest: ReleaseManifest,
    pub tag: String,
    pub published_at: Option<String>,
    pub assets: BTreeMap<String, Asset>,
}

/// Everything one Source publishes: per extension id, its versions newest first.
#[derive(Debug, Clone, Default)]
pub struct Catalogue {
    pub extensions: BTreeMap<String, Vec<Published>>,
    /// Releases that were read but not understood.
    pub problems: Vec<String>,
}

/// The manifests a Release carries, as `(asset name, bytes)`, read by the caller.
pub type ManifestBytes = Vec<(String, Result<Vec<u8>, String>)>;

impl Catalogue {
    /// Assemble the catalogue from `releases` (newest first) and the bytes of
    /// each one's manifests. A manifest that does not hold is a problem of that
    /// Release; the others still list. When two Releases carry the same
    /// version of an extension, the newest Release wins.
    pub fn assemble(releases: &[(Release, ManifestBytes)]) -> Self {
        let mut catalogue = Catalogue::default();
        for (release, manifests) in releases {
            for (name, bytes) in manifests {
                let parsed = bytes
                    .as_ref()
                    .map_err(|why| format!("{}: {why}", release.tag))
                    .and_then(|bytes| {
                        ReleaseManifest::parse(name, bytes)
                            .map_err(|why| format!("{}: {why}", release.tag))
                    });
                let manifest = match parsed {
                    Ok(manifest) => manifest,
                    Err(problem) => {
                        catalogue.problems.push(problem);
                        continue;
                    }
                };
                let versions = catalogue.extensions.entry(manifest.id.clone()).or_default();
                if versions
                    .iter()
                    .any(|p| p.manifest.version == manifest.version)
                {
                    continue;
                }
                versions.push(Published {
                    assets: release
                        .assets
                        .iter()
                        .map(|a| (a.name.clone(), a.clone()))
                        .collect(),
                    tag: release.tag.clone(),
                    published_at: release.published_at.clone(),
                    manifest,
                });
            }
        }
        for versions in catalogue.extensions.values_mut() {
            // Stable: equal numbers (or unreadable ones) keep the Release order.
            versions.sort_by_key(|p| std::cmp::Reverse(numbers(&p.manifest.version)));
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
    let manifest = &published.manifest;
    let id = &manifest.id;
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
    if let Some(contract) = contract_problem(manifest) {
        return Some(contract);
    }
    match instance.target {
        Some(target) if manifest.executables.contains_key(target) => None,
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

fn contract_problem(manifest: &ReleaseManifest) -> Option<Incompatibility> {
    let probe = Manifest::new(&manifest.id, &manifest.name, &manifest.version)
        .requiring_api(&manifest.contract);
    match check_manifests([&probe]) {
        Ok(()) => None,
        Err(RegistrationError::UnreadableApiVersion { required, .. }) => Some(Incompatibility {
            kind: IncompatibilityKind::Contract,
            short: "Unreadable contract".into(),
            reason: format!(
                "it declares the contract `{required}`, which is not MAJOR.MINOR.PATCH"
            ),
        }),
        Err(_) => {
            let newer = numbers(&manifest.contract) > numbers(API_VERSION);
            Some(Incompatibility {
                kind: IncompatibilityKind::Contract,
                short: if newer {
                    "Built for a newer PDO"
                } else {
                    "Built for an older PDO"
                }
                .into(),
                reason: format!(
                    "it is built for extension API {}, this PDO implements extension API {API_VERSION}",
                    manifest.contract
                ),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::marketplace::manifest::ReleaseManifest;

    fn manifest(id: &str, version: &str, contract: &str, targets: &[&str]) -> ReleaseManifest {
        let digest = "b".repeat(64);
        let executables: Vec<String> = targets
            .iter()
            .map(|t| format!(r#""{t}":{{"asset":"{id}-{t}","sha256":"{digest}"}}"#))
            .collect();
        let text = format!(
            r#"{{"format":1,"id":"{id}","name":"{id}","version":"{version}","contract":"{contract}",
            "ui":{{"asset":"{id}-ui.js","sha256":"{digest}"}},"executables":{{{}}}}}"#,
            executables.join(",")
        );
        ReleaseManifest::parse(&format!("{id}.manifest.json"), text.as_bytes()).unwrap()
    }

    fn published(m: ReleaseManifest) -> Published {
        Published {
            manifest: m,
            tag: "v1".into(),
            published_at: None,
            assets: BTreeMap::new(),
        }
    }

    fn instance<'a>(
        compiled: &'a dyn Fn(&str) -> bool,
        reserved: &'a dyn Fn(&str) -> bool,
    ) -> Instance<'a> {
        Instance {
            target: Some("x86_64-unknown-linux-gnu"),
            is_compiled: compiled,
            is_reserved: reserved,
        }
    }

    const LINUX: &str = "x86_64-unknown-linux-gnu";

    #[test]
    fn a_version_that_fits_has_no_incompatibility() {
        let p = published(manifest("demo", "1.0.0", API_VERSION, &[LINUX]));
        assert!(incompatibility(&p, &instance(&|_| false, &|_| false)).is_none());
    }

    #[test]
    fn each_reason_is_named() {
        let none = |_: &str| false;
        let platform = published(manifest(
            "demo",
            "1.0.0",
            API_VERSION,
            &["aarch64-apple-darwin"],
        ));
        let found = incompatibility(&platform, &instance(&none, &none)).unwrap();
        assert_eq!(found.kind, IncompatibilityKind::Platform);
        assert_eq!(found.short, "No build for this platform");

        let old = published(manifest("demo", "1.0.0", "0.0.1", &[LINUX]));
        let found = incompatibility(&old, &instance(&none, &none)).unwrap();
        assert_eq!(found.short, "Built for an older PDO");

        let new = published(manifest("demo", "1.0.0", "99.0.0", &[LINUX]));
        let found = incompatibility(&new, &instance(&none, &none)).unwrap();
        assert_eq!(found.short, "Built for a newer PDO");

        let p = published(manifest("demo", "1.0.0", API_VERSION, &[LINUX]));
        let found = incompatibility(&p, &instance(&|id| id == "demo", &none)).unwrap();
        assert_eq!(found.kind, IncompatibilityKind::Compiled);
        let found = incompatibility(&p, &instance(&none, &|id| id == "demo")).unwrap();
        assert_eq!(found.kind, IncompatibilityKind::Reserved);
    }

    fn release(tag: &str, manifests: &[(&str, &str, &str)]) -> (Release, ManifestBytes) {
        let digest = "c".repeat(64);
        let bytes = manifests
            .iter()
            .map(|(id, version, contract)| {
                let text = format!(
                    r#"{{"format":1,"id":"{id}","name":"{id}","version":"{version}","contract":"{contract}",
                    "ui":{{"asset":"u","sha256":"{digest}"}},
                    "executables":{{"{LINUX}":{{"asset":"x","sha256":"{digest}"}}}}}}"#
                );
                (format!("{id}.manifest.json"), Ok(text.into_bytes()))
            })
            .collect();
        (
            Release {
                tag: tag.into(),
                published_at: None,
                assets: Vec::new(),
            },
            bytes,
        )
    }

    #[test]
    fn a_repository_may_publish_several_extensions_with_their_own_versions() {
        let catalogue = Catalogue::assemble(&[
            release(
                "v0.2.0",
                &[("a", "0.2.0", "0.52.0"), ("b", "1.0.0", "0.52.0")],
            ),
            release("v0.1.0", &[("a", "0.1.0", "0.52.0")]),
        ]);
        let versions = |id: &str| -> Vec<&str> {
            catalogue.extensions[id]
                .iter()
                .map(|p| p.manifest.version.as_str())
                .collect()
        };
        assert_eq!(versions("a"), ["0.2.0", "0.1.0"]);
        assert_eq!(versions("b"), ["1.0.0"]);
        assert!(catalogue.problems.is_empty());
    }

    #[test]
    fn a_malformed_release_is_a_problem_and_hides_nothing_else() {
        let mut bad = release("v0.2.0", &[]);
        bad.1.push(("a.manifest.json".into(), Ok(b"{".to_vec())));
        bad.1
            .push(("c.manifest.json".into(), Err("it answered 404".into())));
        let catalogue = Catalogue::assemble(&[bad, release("v0.1.0", &[("a", "0.1.0", "0.52.0")])]);
        assert_eq!(catalogue.problems.len(), 2);
        assert!(catalogue.problems[0].starts_with("v0.2.0:"));
        assert_eq!(catalogue.extensions["a"].len(), 1);
    }

    #[test]
    fn the_same_version_in_two_releases_lists_once_from_the_newest() {
        let catalogue = Catalogue::assemble(&[
            release("v2", &[("a", "1.0.0", "0.52.0")]),
            release("v1", &[("a", "1.0.0", "0.52.0")]),
        ]);
        assert_eq!(catalogue.extensions["a"].len(), 1);
        assert_eq!(catalogue.extensions["a"][0].tag, "v2");
    }
}
