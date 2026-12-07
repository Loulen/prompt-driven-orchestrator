//! The Index de Source: the file a Source publishes and the core reads, read
//! and validated. Its layout is documented in
//! `docs/reference/extension-release.md`. An index that does not hold (an
//! unknown format, a version listed twice, a digest that is not SHA-256) is an
//! error of its Source, never half-listed.

use std::collections::{BTreeMap, BTreeSet};

use reqwest::Url;
use serde::Deserialize;

use super::address::is_fetchable;

/// The only layout of the index this PDO reads.
pub const FORMAT: u32 = 1;

/// One file a version publishes: where to download it, and what the download
/// must be.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct File {
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

/// What a version adds to PDO besides running: each list is names or labels.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Adds {
    #[serde(default)]
    pub screens: Vec<String>,
    #[serde(default)]
    pub settings_pages: Vec<String>,
    #[serde(default)]
    pub commands: Vec<String>,
    #[serde(default)]
    pub web_addresses: Vec<String>,
    #[serde(default)]
    pub skills: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct VersionEntry {
    pub version: String,
    /// The Version de contrat the extension is built against.
    pub contract: String,
    /// The hooks it declares. Absent: it declares none (a kit older than the
    /// hooks) and is sent every hook.
    #[serde(default)]
    pub hooks: Option<Vec<String>>,
    #[serde(default)]
    pub adds: Adds,
    /// When it was published (RFC 3339).
    #[serde(default)]
    pub published_at: Option<String>,
    pub ui: File,
    pub executables: BTreeMap<String, File>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ExtensionEntry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// The full address of the README.
    #[serde(default)]
    pub readme: Option<String>,
    pub versions: Vec<VersionEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Index {
    pub format: u32,
    pub extensions: Vec<ExtensionEntry>,
}

impl Index {
    /// Read the index in `bytes`: well formed, a format this PDO reads, valid
    /// ids, digests and addresses, each version once per extension.
    pub fn parse(bytes: &[u8], local: bool) -> Result<Self, String> {
        // The format first: a newer layout may not parse as this one.
        #[derive(Deserialize)]
        struct Header {
            format: u32,
        }
        let header: Header = serde_json::from_slice(bytes)
            .map_err(|e| format!("The index is not one PDO reads: {e}"))?;
        if header.format != FORMAT {
            return Err(format!(
                "The index has format {}, this PDO reads format {FORMAT}",
                header.format
            ));
        }
        let index: Index = serde_json::from_slice(bytes)
            .map_err(|e| format!("The index is not one PDO reads: {e}"))?;
        index.validate(local)?;
        Ok(index)
    }

    fn validate(&self, local: bool) -> Result<(), String> {
        let mut ids = BTreeSet::new();
        for extension in &self.extensions {
            let id = &extension.id;
            if !valid_id(id) {
                return Err(format!(
                    "The index declares the invalid id `{id}`: lowercase letters, digits and `-`"
                ));
            }
            if !ids.insert(id.as_str()) {
                return Err(format!("The index lists `{id}` twice"));
            }
            if extension.name.trim().is_empty() {
                return Err(format!("`{id}` has no name in the index"));
            }
            if extension.versions.is_empty() {
                return Err(format!("`{id}` lists no version in the index"));
            }
            if let Some(readme) = &extension.readme {
                check_address(readme, &format!("the README of `{id}`"), local)?;
            }
            let mut versions = BTreeSet::new();
            for version in &extension.versions {
                if version.version.trim().is_empty() {
                    return Err(format!("`{id}` has a version with no number in the index"));
                }
                if !versions.insert(version.version.as_str()) {
                    return Err(format!(
                        "The index lists version {} of `{id}` twice",
                        version.version
                    ));
                }
                version.validate(id, local)?;
            }
        }
        Ok(())
    }
}

impl VersionEntry {
    fn validate(&self, id: &str, local: bool) -> Result<(), String> {
        let which = format!("{id} {}", self.version);
        if self.executables.is_empty() {
            return Err(format!("{which} lists no executable in the index"));
        }
        let files = self
            .executables
            .iter()
            .map(|(target, file)| (format!("the executable of {which} for {target}"), file))
            .chain(std::iter::once((
                format!("the UI bundle of {which}"),
                &self.ui,
            )));
        for (what, file) in files {
            check_address(&file.url, &what, local)?;
            if file.sha256.len() != 64 || !file.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(format!("{what} has a digest that is not a SHA-256 in hex"));
            }
        }
        Ok(())
    }
}

fn valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// `url` as a full address PDO may fetch.
/// `local`: the index was read on this machine, so plain http to it is allowed.
pub fn check_address(url: &str, what: &str, local: bool) -> Result<Url, String> {
    let parsed = Url::parse(url).map_err(|_| {
        format!("{what} has `{url}`, which is not a full address: the index gives full addresses")
    })?;
    if !is_fetchable(&parsed, local) {
        return Err(format!("{what} has `{url}`: only https addresses"));
    }
    Ok(parsed)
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
pub(crate) mod tests {
    use super::*;

    pub(crate) fn json(id: &str, versions: &[&str]) -> String {
        let digest = "a".repeat(64);
        let versions: Vec<String> = versions
            .iter()
            .map(|v| {
                format!(
                    r#"{{"version":"{v}","contract":"1.0","hooks":["on_event"],
                    "adds":{{"screens":["Home"]}},"published_at":"2026-12-05T10:00:00Z",
                    "ui":{{"url":"https://files.example.org/{id}-ui.js","sha256":"{digest}","size":12}},
                    "executables":{{"x86_64-unknown-linux-gnu":
                      {{"url":"https://files.example.org/{id}-x","sha256":"{digest}","size":34}}}}}}"#
                )
            })
            .collect();
        format!(
            r#"{{"format":1,"extensions":[{{"id":"{id}","name":"{id}","description":"d",
            "readme":"https://files.example.org/{id}/README.md","versions":[{}]}}]}}"#,
            versions.join(",")
        )
    }

    #[test]
    fn a_valid_index_is_read() {
        let index = Index::parse(json("demo", &["1.0.0", "0.9.0"]).as_bytes(), false).unwrap();
        assert_eq!(index.extensions[0].versions.len(), 2);
        assert_eq!(index.extensions[0].versions[0].adds.screens, ["Home"]);
        assert_eq!(index.extensions[0].versions[0].executables.len(), 1);
    }

    #[test]
    fn a_format_it_does_not_know_is_an_error_even_when_the_rest_differs() {
        let why = Index::parse(br#"{"format":2,"anything":[]}"#, false).unwrap_err();
        assert!(why.contains("format 2"), "{why}");
        let text = json("demo", &["1.0.0"]).replace("\"format\":1", "\"format\":2");
        assert!(Index::parse(text.as_bytes(), false).is_err());
    }

    #[test]
    fn a_version_listed_twice_is_an_error() {
        let why = Index::parse(json("demo", &["1.0.0", "1.0.0"]).as_bytes(), false).unwrap_err();
        assert!(why.contains("1.0.0") && why.contains("twice"), "{why}");
    }

    #[test]
    fn garbage_bad_digests_ids_and_addresses_are_refused() {
        assert!(Index::parse(b"nope", false).is_err());
        let text = json("demo", &["1.0.0"]).replace(&"a".repeat(64), "zz");
        assert!(Index::parse(text.as_bytes(), false)
            .unwrap_err()
            .contains("SHA-256"));
        assert!(Index::parse(json("Demo", &["1.0.0"]).as_bytes(), false).is_err());
        let relative =
            json("demo", &["1.0.0"]).replace("https://files.example.org/demo-x", "demo-x");
        assert!(Index::parse(relative.as_bytes(), false)
            .unwrap_err()
            .contains("full address"));
        let http = json("demo", &["1.0.0"])
            .replace("https://files.example.org/demo-x", "http://x.org/demo-x");
        assert!(Index::parse(http.as_bytes(), false)
            .unwrap_err()
            .contains("https"));
        // A remote index cannot point the daemon at a plain-http service of its own machine.
        let local = json("demo", &["1.0.0"])
            .replace("https://files.example.org/demo-x", "http://127.0.0.1:9/x");
        assert!(Index::parse(local.as_bytes(), false).is_err());
        assert!(Index::parse(local.as_bytes(), true).is_ok());
    }

    #[test]
    fn versions_order_as_numbers() {
        assert!(numbers("0.10.0") > numbers("0.9.9"));
        assert_eq!(numbers("1.2"), Some((1, 2, 0)));
        assert_eq!(numbers("1.2.3-rc1"), Some((1, 2, 3)));
        assert_eq!(numbers("x"), None);
    }
}
