//! The Sources d'extensions an Administrator added, and the tokens of the
//! private ones. `sources.json` lists the Sources; the tokens live apart,
//! in `tokens.json` with mode 0600, and are never read back to a caller.
//! `defaults-offered.json` lists the Sources par défaut this instance has
//! already offered: one its Administrator removed is never offered again.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::client::Token;

/// One Source as it is persisted: a repository or an index address, public
/// or read with a token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceRecord {
    /// `owner/name`, or the https address of the index.
    pub repo: String,
    pub private: bool,
    /// Listed by the instance as a Source par défaut, not added by hand.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub default: bool,
}

/// The persisted Sources and their tokens, in a folder.
#[derive(Debug, Clone)]
pub struct SourceStore {
    root: PathBuf,
}

impl SourceStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn list_path(&self) -> PathBuf {
        self.root.join("sources.json")
    }

    fn tokens_path(&self) -> PathBuf {
        self.root.join("tokens.json")
    }

    fn offered_path(&self) -> PathBuf {
        self.root.join("defaults-offered.json")
    }

    /// The JSON list at `path`: empty when the file does not exist, `Err`
    /// when it exists and cannot be read.
    fn strict_list<T: serde::de::DeserializeOwned>(path: &Path) -> std::io::Result<Vec<T>> {
        match std::fs::read_to_string(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(e),
            Ok(text) => serde_json::from_str(&text).map_err(|e| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("{} is unreadable ({e})", path.display()),
                )
            }),
        }
    }

    /// List each of `defaults` this instance never offered, marked as a
    /// default, then remember it as offered. One already offered is left as
    /// the Administrator left it (removed, most often); one they already added
    /// by hand stays theirs, unmarked. Returns the Sources it listed.
    ///
    /// An unreadable `sources.json` or `defaults-offered.json` offers nothing
    /// and writes nothing (`Err`): neither the Administrator's Sources nor the
    /// defaults they removed are overwritten by a start.
    pub fn offer_defaults(&self, defaults: &[String]) -> std::io::Result<Vec<String>> {
        if defaults.is_empty() {
            return Ok(Vec::new());
        }
        let mut offered: Vec<String> = Self::strict_list(&self.offered_path())?;
        let fresh: Vec<&String> = defaults
            .iter()
            .filter(|d| !offered.iter().any(|o| o.eq_ignore_ascii_case(d)))
            .collect();
        if fresh.is_empty() {
            return Ok(Vec::new());
        }
        let mut records: Vec<SourceRecord> = Self::strict_list(&self.list_path())?;
        let mut listed = Vec::new();
        for default in fresh {
            if !records.iter().any(|r| r.repo.eq_ignore_ascii_case(default)) {
                records.push(SourceRecord {
                    repo: default.clone(),
                    private: false,
                    default: true,
                });
                listed.push(default.clone());
            }
            offered.push(default.clone());
        }
        self.save(&records)?;
        write_atomically(
            &self.offered_path(),
            &serde_json::to_vec_pretty(&offered)?,
            false,
        )?;
        Ok(listed)
    }

    /// The Sources, in the order they were added. An unreadable list is an empty
    /// one, said in the log.
    pub fn load(&self) -> Vec<SourceRecord> {
        match std::fs::read_to_string(self.list_path()) {
            Err(_) => Vec::new(),
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|e| {
                tracing::error!(
                    "the list of extension Sources {} is unreadable ({e}): none is read",
                    self.list_path().display()
                );
                Vec::new()
            }),
        }
    }

    pub fn save(&self, sources: &[SourceRecord]) -> std::io::Result<()> {
        write_atomically(
            &self.list_path(),
            &serde_json::to_vec_pretty(sources)?,
            false,
        )
    }

    pub fn token(&self, repo: &str) -> Option<Token> {
        self.tokens().remove(repo).and_then(Token::new)
    }

    fn tokens(&self) -> BTreeMap<String, String> {
        std::fs::read_to_string(self.tokens_path())
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Remember `token` for `repo`, or forget it with `None`.
    pub fn set_token(&self, repo: &str, token: Option<&Token>) -> std::io::Result<()> {
        let mut tokens = self.tokens();
        match token {
            Some(token) => tokens.insert(repo.to_string(), token.reveal().to_string()),
            None => tokens.remove(repo),
        };
        write_atomically(
            &self.tokens_path(),
            &serde_json::to_vec_pretty(&tokens)?,
            true,
        )
    }
}

/// Write `bytes` to `path` through a temporary file; `private` makes it
/// readable by the daemon's user only.
fn write_atomically(path: &Path, bytes: &[u8], private: bool) -> std::io::Result<()> {
    use std::io::Write;
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(
        ".{}.tmp",
        path.file_name().unwrap_or_default().to_string_lossy()
    ));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_and_tokens_survive_a_restart_and_the_token_file_is_private() {
        let dir = tempfile::tempdir().unwrap();
        let store = SourceStore::new(dir.path().join("sources"));
        assert!(store.load().is_empty());
        let record = SourceRecord {
            repo: "acme/tools".into(),
            private: true,
            default: false,
        };
        store.save(std::slice::from_ref(&record)).unwrap();
        store
            .set_token("acme/tools", Token::new("s3cret").as_ref())
            .unwrap();
        let again = SourceStore::new(dir.path().join("sources"));
        assert_eq!(again.load(), [record]);
        assert_eq!(again.token("acme/tools").unwrap().reveal(), "s3cret");
        let listed = std::fs::read_to_string(dir.path().join("sources/sources.json")).unwrap();
        assert!(!listed.contains("s3cret"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.path().join("sources/tokens.json"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        again.set_token("acme/tools", None).unwrap();
        assert!(again.token("acme/tools").is_none());
    }

    fn defaults(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn repos(store: &SourceStore) -> Vec<(String, bool)> {
        store
            .load()
            .into_iter()
            .map(|r| (r.repo, r.default))
            .collect()
    }

    #[test]
    fn a_default_is_listed_once_and_marked() {
        let dir = tempfile::tempdir().unwrap();
        let store = SourceStore::new(dir.path());
        assert_eq!(
            store.offer_defaults(&defaults(&["acme/tools"])).unwrap(),
            ["acme/tools"]
        );
        assert!(store
            .offer_defaults(&defaults(&["acme/tools"]))
            .unwrap()
            .is_empty());
        assert_eq!(repos(&store), [("acme/tools".to_string(), true)]);
    }

    #[test]
    fn a_removed_default_is_not_offered_again_but_a_new_one_is() {
        let dir = tempfile::tempdir().unwrap();
        let store = SourceStore::new(dir.path());
        store.offer_defaults(&defaults(&["acme/tools"])).unwrap();
        store.save(&[]).unwrap();

        let listed = store
            .offer_defaults(&defaults(&["acme/tools", "acme/more"]))
            .unwrap();

        assert_eq!(listed, ["acme/more"]);
        assert_eq!(repos(&store), [("acme/more".to_string(), true)]);
    }

    #[test]
    fn a_default_already_added_by_hand_stays_an_ordinary_source() {
        let dir = tempfile::tempdir().unwrap();
        let store = SourceStore::new(dir.path());
        store
            .save(&[SourceRecord {
                repo: "Acme/Tools".into(),
                private: false,
                default: false,
            }])
            .unwrap();

        assert!(store
            .offer_defaults(&defaults(&["acme/tools"]))
            .unwrap()
            .is_empty());

        assert_eq!(repos(&store), [("Acme/Tools".to_string(), false)]);
        store.save(&[]).unwrap();
        store.offer_defaults(&defaults(&["acme/tools"])).unwrap();
        assert!(store.load().is_empty(), "offered once, even unmarked");
    }

    #[test]
    fn an_unreadable_list_is_neither_offered_to_nor_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let store = SourceStore::new(dir.path());
        std::fs::write(dir.path().join("sources.json"), "{not json").unwrap();
        assert!(store.offer_defaults(&defaults(&["acme/tools"])).is_err());
        assert_eq!(
            std::fs::read_to_string(dir.path().join("sources.json")).unwrap(),
            "{not json"
        );

        std::fs::write(dir.path().join("sources.json"), "[]").unwrap();
        std::fs::write(dir.path().join("defaults-offered.json"), "oops").unwrap();
        assert!(store.offer_defaults(&defaults(&["acme/tools"])).is_err());
        assert!(
            store.load().is_empty(),
            "a removed default does not come back"
        );
    }

    #[test]
    fn no_default_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let store = SourceStore::new(dir.path().join("sources"));
        store.offer_defaults(&[]).unwrap();
        assert!(!dir.path().join("sources").exists());
    }

    #[test]
    fn a_token_never_prints() {
        assert!(!format!("{:?}", Token::new("s3cret").unwrap()).contains("s3cret"));
    }
}
