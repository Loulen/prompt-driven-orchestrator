//! The manifest a Release publishes for one version of one extension
//! (`<id>.manifest.json`, `docs/reference/extension-release.md`), read and
//! validated: a Release whose manifest does not hold is reported, never
//! half-listed.

use std::collections::BTreeMap;

use serde::Deserialize;

/// The only layout of the manifest this PDO reads.
pub const FORMAT: u32 = 1;

/// One asset the manifest points at, with the digest (and, when the manifest
/// announces it, the size) a download must match.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Announced {
    pub asset: String,
    pub sha256: String,
    #[serde(default)]
    pub size: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ReleaseManifest {
    pub format: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    /// The Version de contrat the extension is built against.
    pub contract: String,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub hooks: Vec<String>,
    #[serde(default)]
    pub readme: Option<String>,
    pub ui: Announced,
    pub executables: BTreeMap<String, Announced>,
}

impl ReleaseManifest {
    /// Read the manifest in `bytes`, published as asset `asset_name`.
    pub fn parse(asset_name: &str, bytes: &[u8]) -> Result<Self, String> {
        let manifest: ReleaseManifest = serde_json::from_slice(bytes)
            .map_err(|e| format!("`{asset_name}` is not a manifest PDO reads: {e}"))?;
        manifest.validate(asset_name)?;
        Ok(manifest)
    }

    fn validate(&self, asset_name: &str) -> Result<(), String> {
        if self.format != FORMAT {
            return Err(format!(
                "`{asset_name}` has format {}, this PDO reads format {FORMAT}",
                self.format
            ));
        }
        let valid_id = {
            let mut chars = self.id.chars();
            chars
                .next()
                .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
                && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        };
        if !valid_id {
            return Err(format!(
                "`{asset_name}` declares the invalid id `{}`: lowercase letters, digits and `-`",
                self.id
            ));
        }
        if asset_name != format!("{}.manifest.json", self.id) {
            return Err(format!(
                "`{asset_name}` declares the id `{}`: the asset must be named `{}.manifest.json`",
                self.id, self.id
            ));
        }
        if self.version.trim().is_empty() || self.name.trim().is_empty() {
            return Err(format!("`{asset_name}` has no name or no version"));
        }
        if self.executables.is_empty() {
            return Err(format!("`{asset_name}` lists no executable"));
        }
        let digests = self
            .executables
            .values()
            .chain(std::iter::once(&self.ui))
            .map(|a| &a.sha256);
        for digest in digests {
            if digest.len() != 64 || !digest.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(format!(
                    "`{asset_name}` holds a digest that is not a SHA-256 in hex"
                ));
            }
        }
        Ok(())
    }
}

/// `1.2.3` as numbers, for ordering. `None` when it is not `MAJOR[.MINOR[.PATCH]]`
/// (a pre-release suffix after `-` or `+` is ignored).
pub fn numbers(version: &str) -> Option<(u64, u64, u64)> {
    let core = version.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().map_or(Some(0), |p| p.parse().ok())?;
    let patch = parts.next().map_or(Some(0), |p| p.parse().ok())?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn json(id: &str, version: &str) -> String {
        let digest = "a".repeat(64);
        format!(
            r#"{{"format":1,"id":"{id}","name":"{id}","version":"{version}","contract":"0.52.0",
            "capabilities":["serve routes"],"hooks":["on_event"],
            "ui":{{"asset":"{id}-ui.js","sha256":"{digest}"}},
            "executables":{{"x86_64-unknown-linux-gnu":{{"asset":"{id}-x","sha256":"{digest}"}}}}}}"#
        )
    }

    #[test]
    fn a_valid_manifest_is_read() {
        let m =
            ReleaseManifest::parse("demo.manifest.json", json("demo", "1.0.0").as_bytes()).unwrap();
        assert_eq!(m.capabilities, ["serve routes"]);
        assert_eq!(m.executables.len(), 1);
    }

    #[test]
    fn a_manifest_named_for_another_id_is_refused() {
        let why = ReleaseManifest::parse("other.manifest.json", json("demo", "1.0.0").as_bytes())
            .unwrap_err();
        assert!(why.contains("demo.manifest.json"), "{why}");
    }

    #[test]
    fn a_format_it_does_not_know_is_refused() {
        let text = json("demo", "1.0.0").replace("\"format\":1", "\"format\":2");
        assert!(ReleaseManifest::parse("demo.manifest.json", text.as_bytes()).is_err());
    }

    #[test]
    fn garbage_and_bad_digests_are_refused() {
        assert!(ReleaseManifest::parse("demo.manifest.json", b"nope").is_err());
        let text = json("demo", "1.0.0").replace(&"a".repeat(64), "zz");
        assert!(ReleaseManifest::parse("demo.manifest.json", text.as_bytes()).is_err());
    }

    #[test]
    fn versions_order_as_numbers() {
        assert!(numbers("0.10.0") > numbers("0.9.9"));
        assert_eq!(numbers("1.2"), Some((1, 2, 0)));
        assert_eq!(numbers("1.2.3-rc1"), Some((1, 2, 3)));
        assert_eq!(numbers("x"), None);
    }
}
