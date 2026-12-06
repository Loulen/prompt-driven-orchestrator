//! The Sources d'extensions an Administrator added, and the tokens of the
//! private ones. `sources.json` lists the repositories; the tokens live apart,
//! in `tokens.json` with mode 0600, and are never read back to a caller.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::github::Token;

/// One Source as it is persisted: a repository, public or read with a token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceRecord {
    /// `owner/name`.
    pub repo: String,
    pub private: bool,
}

/// `owner/name` of the repository `input` names: `owner/name`,
/// `https://github.com/owner/name(.git)` or `github.com/owner/name`.
pub fn parse_repo(input: &str) -> Result<String, String> {
    let trimmed = input.trim().trim_end_matches('/');
    let path = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or(trimmed);
    let path = path
        .strip_prefix("www.github.com/")
        .or_else(|| path.strip_prefix("github.com/"))
        .unwrap_or(path);
    let path = path.strip_suffix(".git").unwrap_or(path);
    let mut parts = path.split('/');
    let (Some(owner), Some(name), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err(format!(
            "`{trimmed}` is not a GitHub repository: write it `owner/name`"
        ));
    };
    let valid = |part: &str, dots: bool| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || (dots && c == '.'))
    };
    if !valid(owner, false) || !valid(name, true) || name == "." || name == ".." {
        return Err(format!(
            "`{trimmed}` is not a GitHub repository: write it `owner/name`"
        ));
    }
    Ok(format!("{owner}/{name}"))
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
    fn a_repository_is_written_in_the_ways_people_copy_it() {
        for input in [
            "acme/tools",
            " acme/tools/ ",
            "https://github.com/acme/tools",
            "https://github.com/acme/tools.git",
            "github.com/acme/tools",
        ] {
            assert_eq!(parse_repo(input).unwrap(), "acme/tools", "{input}");
        }
    }

    #[test]
    fn something_else_is_refused() {
        for input in [
            "",
            "acme",
            "a/b/c",
            "https://gitlab.com/a/b/c",
            "a b/c",
            "../x",
            "a/..",
        ] {
            assert!(parse_repo(input).is_err(), "{input}");
        }
    }

    #[test]
    fn sources_and_tokens_survive_a_restart_and_the_token_file_is_private() {
        let dir = tempfile::tempdir().unwrap();
        let store = SourceStore::new(dir.path().join("sources"));
        assert!(store.load().is_empty());
        let record = SourceRecord {
            repo: "acme/tools".into(),
            private: true,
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

    #[test]
    fn a_token_never_prints() {
        assert!(!format!("{:?}", Token::new("s3cret").unwrap()).contains("s3cret"));
    }
}
